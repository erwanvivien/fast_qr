//! `QRCode` need a way to define if they are readable, using a
//! scoring system. The lesser, the better.
//!
//! Every row and column is packed into a bitset so the penalty rules can be
//! evaluated on whole words instead of module by module.

#![warn(missing_docs)]

#[cfg(test)]
use crate::module::Module;
use crate::qr::QR_MAX_WIDTH;
use crate::QRCode;

use super::hardcode;

#[cfg(test)]
pub fn test_score_line(l: &[Module]) -> u32 {
    runs(Bits::from_modules(l), l.len())
}

#[cfg(test)]
pub fn test_score_pattern(l: &[Module]) -> u32 {
    finder_patterns(Bits::from_modules(l), l.len())
}

#[cfg(test)]
pub fn test_matrix_dark_modules(qr: &QRCode) -> u32 {
    let mut scorer = Scorer::new();
    scorer.pack(qr);
    dark_module_score(&scorer.rows[..qr.size], qr.size)
}

#[cfg(test)]
pub fn test_matrix_pattern_and_line(qr: &QRCode) -> (u32, u32, u32) {
    let mut scorer = Scorer::new();
    scorer.pack(qr);
    let (rows, cols) = (&scorer.rows, &scorer.cols);
    let n = qr.size;
    let line_score = rows[..n].iter().map(|&r| runs(r, n)).sum();
    let col_score = cols[..n].iter().map(|&c| runs(c, n)).sum();
    let patt_score = rows[..n]
        .iter()
        .chain(&cols[..n])
        .map(|&l| finder_patterns(l, n))
        .sum();
    (line_score, col_score, patt_score)
}

#[cfg(test)]
pub fn test_matrix_score_squares(qr: &QRCode) -> u32 {
    let mut scorer = Scorer::new();
    scorer.pack(qr);
    blocks(&scorer.rows[..qr.size], qr.size)
}

/// Number of 64-bit words of a line: a version 40 line (177 modules) plus the
/// 14 light modules of padding used by [`finder_patterns`] fit in 192 bits,
/// as do the 184 lines of a [`Scorer`] (one bit per line for columns).
const WORDS: usize = 3;

/// A line of modules, bit `i` being the module at index `i` (dark = 1).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
struct Bits([u64; WORDS]);

impl Bits {
    const ZERO: Self = Bits([0; WORDS]);

    #[cfg(test)]
    fn from_modules(line: &[Module]) -> Self {
        let mut bits = Bits::ZERO;
        for (i, module) in line.iter().enumerate() {
            if module.value() {
                bits.set(i);
            }
        }
        bits
    }

    #[cfg(test)]
    fn set(&mut self, i: usize) {
        self.0[i / 64] |= 1 << (i % 64);
    }

    /// Bits `0..n` set
    #[inline(always)]
    fn low(n: usize) -> Self {
        let mut out = Bits::ZERO;
        for (w, word) in out.0.iter_mut().enumerate() {
            let start = w * 64;
            *word = if n >= start + 64 {
                u64::MAX
            } else if n > start {
                (1 << (n - start)) - 1
            } else {
                0
            };
        }
        out
    }

    /// Bit `i` of the result is bit `i + k` of `self`, `0 < k < 64`
    #[inline(always)]
    fn shr(self, k: u32) -> Self {
        let w = self.0;
        Bits([
            (w[0] >> k) | (w[1] << (64 - k)),
            (w[1] >> k) | (w[2] << (64 - k)),
            w[2] >> k,
        ])
    }

    /// Bit `i + k` of the result is bit `i` of `self`, `0 < k < 64`
    #[inline(always)]
    fn shl(self, k: u32) -> Self {
        let w = self.0;
        Bits([
            w[0] << k,
            (w[1] << k) | (w[0] >> (64 - k)),
            (w[2] << k) | (w[1] >> (64 - k)),
        ])
    }

    #[inline(always)]
    fn and(self, o: Self) -> Self {
        Bits([self.0[0] & o.0[0], self.0[1] & o.0[1], self.0[2] & o.0[2]])
    }

    #[inline(always)]
    fn xor(self, o: Self) -> Self {
        Bits([self.0[0] ^ o.0[0], self.0[1] ^ o.0[1], self.0[2] ^ o.0[2]])
    }

    #[inline(always)]
    fn not(self) -> Self {
        Bits([!self.0[0], !self.0[1], !self.0[2]])
    }

    #[inline(always)]
    fn count(self) -> u32 {
        self.0.iter().map(|w| w.count_ones()).sum()
    }
}

/// Lines stored by [`Scorer`]: [`QR_MAX_WIDTH`] rounded up to a multiple of 8,
/// so columns can be transposed from whole 8x8 blocks.
const MAX_LINES: usize = (QR_MAX_WIDTH + 7) / 8 * 8;

/// Gathers bit 0 of each of the 8 bytes of `x` into one byte (byte `k` to bit
/// `k`). Each byte's bit lands on a distinct bit of the product, so no carry
/// disturbs the top byte.
#[inline(always)]
fn gather_bits(x: u64) -> u64 {
    ((x & 0x0101_0101_0101_0101).wrapping_mul(0x0102_0408_1020_4080)) >> 56
}

/// Transposes an 8x8 bit matrix: bit `8 * r + c` moves to bit `8 * c + r`
/// (Hacker's Delight, `transpose8`).
#[inline(always)]
fn transpose8(mut x: u64) -> u64 {
    x = (x & 0xAA55_AA55_AA55_AA55)
        | ((x & 0x00AA_00AA_00AA_00AA) << 7)
        | ((x >> 7) & 0x00AA_00AA_00AA_00AA);
    x = (x & 0xCCCC_3333_CCCC_3333)
        | ((x & 0x0000_CCCC_0000_CCCC) << 14)
        | ((x >> 14) & 0x0000_CCCC_0000_CCCC);
    x = (x & 0xF0F0_F0F0_0F0F_0F0F)
        | ((x & 0x0000_0000_F0F0_F0F0) << 28)
        | ((x >> 28) & 0x0000_0000_F0F0_F0F0);
    x
}

/// Scores matrices, reusing its row and column bitsets between calls
pub(crate) struct Scorer {
    rows: [Bits; MAX_LINES],
    cols: [Bits; MAX_LINES],
}

impl Scorer {
    pub(crate) const fn new() -> Self {
        Scorer {
            rows: [Bits::ZERO; MAX_LINES],
            cols: [Bits::ZERO; MAX_LINES],
        }
    }

    /// Packs the rows and the columns of the matrix into bitsets
    fn pack(&mut self, qr: &QRCode) {
        let n = qr.size;
        let padded = (n + 7) / 8 * 8;

        for (row, line) in self.rows[..n]
            .iter_mut()
            .zip(qr.data[..n * n].chunks_exact(n))
        {
            *row = Bits::ZERO;
            for (i, chunk) in line.chunks(8).enumerate() {
                let bytes = chunk
                    .iter()
                    .enumerate()
                    .fold(0u64, |acc, (k, m)| acc | (u64::from(m.0) << (8 * k)));
                row.0[i / 8] |= gather_bits(bytes) << (8 * (i % 8));
            }
        }
        for row in &mut self.rows[n..padded] {
            *row = Bits::ZERO;
        }

        for col in &mut self.cols[..padded] {
            *col = Bits::ZERO;
        }
        for block_row in 0..padded / 8 {
            let rows = &self.rows[block_row * 8..block_row * 8 + 8];
            for block_col in 0..padded / 8 {
                let (word, shift) = (block_col / 8, 8 * (block_col % 8));
                let block = rows.iter().enumerate().fold(0u64, |acc, (r, row)| {
                    acc | (((row.0[word] >> shift) & 0xFF) << (8 * r))
                });
                let block = transpose8(block);
                let (out_word, out_shift) = (block_row / 8, 8 * (block_row % 8));
                for c in 0..8 {
                    self.cols[block_col * 8 + c].0[out_word] |=
                        ((block >> (8 * c)) & 0xFF) << out_shift;
                }
            }
        }
    }

    /// Computes the penalty score of the matrix
    pub(crate) fn score(&mut self, qr: &QRCode) -> u32 {
        let n = qr.size;
        self.pack(qr);
        let (rows, cols) = (&self.rows[..n], &self.cols[..n]);

        let lines: u32 = rows
            .iter()
            .chain(cols)
            .map(|&line| runs(line, n) + finder_patterns(line, n))
            .sum();

        lines + blocks(rows, n) + dark_module_score(rows, n)
    }
}

/// ISO/IEC 18004 rule N1: each run of 5 or more same-colored modules in a
/// line scores 3, plus 1 per module beyond 5.
fn runs(line: Bits, n: usize) -> u32 {
    // A run of length L >= 5 contains L - 4 windows of 5 same-colored modules,
    // and scores L - 2 = (L - 4) + 2: count the windows, plus 2 per run.
    let same = line.xor(line.shr(1)).not().and(Bits::low(n - 1));
    let windows = same.and(same.shr(1)).and(same.shr(2)).and(same.shr(3));
    let run_starts = windows.and(windows.shl(1).not());
    windows.count() + 2 * run_starts.count()
}

/// ISO/IEC 18004 rule N2: each 2x2 block of same-colored modules scores 3.
fn blocks(rows: &[Bits], n: usize) -> u32 {
    let valid = Bits::low(n - 1);
    rows.windows(2)
        .map(|pair| {
            let (r0, r1) = (pair[0], pair[1]);
            let same_vertical = r0.xor(r1).not();
            let same_horizontal = r0.xor(r0.shr(1)).not();
            same_vertical
                .and(same_vertical.shr(1))
                .and(same_horizontal)
                .and(valid)
                .count()
                * 3
        })
        .sum()
}

/// ISO/IEC 18004 rule N3: a 1011101 finder lookalike preceded or followed by
/// four light modules scores 40 (twice when light on both sides). Modules
/// beyond the symbol edge count as light (the quiet zone), matching the
/// reference implementations; patterns spanning data and function modules
/// change with the mask and are counted.
fn finder_patterns(line: Bits, n: usize) -> u32 {
    // The line padded with 10 light modules before (so every window ending
    // on a module is complete) and 4 after (the trailing quiet zone).
    let padded = line.shl(10);
    let light = padded.not();

    // Bit `s` set when the 1011101 core starts at `s`
    let core = padded
        .and(light.shr(1))
        .and(padded.shr(2))
        .and(padded.shr(3))
        .and(padded.shr(4))
        .and(light.shr(5))
        .and(padded.shr(6));
    // Bit `s` set when 4 light modules start at `s`
    let four_light = light.and(light.shr(1)).and(light.shr(2)).and(light.shr(3));

    // Window starts: the last window ends on the last padding module
    let starts = Bits::low(n + 4);
    let light_before = four_light.and(core.shr(4)).and(starts);
    let light_after = core.and(four_light.shr(7)).and(starts);

    (light_before.count() + light_after.count()) * 40
}

/// ISO/IEC 18004 rule N4: 10 points per 5% of dark modules away from 50%
fn dark_module_score(rows: &[Bits], n: usize) -> u32 {
    let dark_modules: usize = rows.iter().map(|r| r.count() as usize).sum();
    let percent = (dark_modules * 100) / (n * n);
    u32::from(hardcode::PERCENT_SCORE[percent])
}

/// Computes the score for the matrix
/// - runs: N - 2 points for each line with N consecutive modules of the same color (N >= 5)
/// - finder lookalikes: 40 points for each [TFTTTFT] pattern next to four light modules
/// - blocks: 3 points for each 2x2 square (black or white)
/// - dark balance: 10 points for each 5% of dark modules away from 50%
#[cfg(test)]
pub fn score(qr: &QRCode) -> u32 {
    Scorer::new().score(qr)
}
