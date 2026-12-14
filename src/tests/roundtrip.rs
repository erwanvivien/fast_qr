//! Spec-based reader: decodes generated symbols back to their input using only
//! ISO/IEC 18004 definitions (geometry, mask formulas, BCH format codes,
//! Reed-Solomon syndromes, bitstream syntax). Plays the role of the decoder
//! roundtrip tests found in other QR crates, without depending on a decoder.

use crate::encode::Mode;
use crate::hardcode;
use crate::{Mask, QRBuilder, QRCode, Version, ECL};

pub const ECLS: [ECL; 4] = [ECL::L, ECL::M, ECL::Q, ECL::H];
pub const MODES: [Mode; 3] = [Mode::Numeric, Mode::Alphanumeric, Mode::Byte];
pub const MASKS: [Mask; 8] = [
    Mask::Checkerboard,
    Mask::HorizontalLines,
    Mask::VerticalLines,
    Mask::DiagonalLines,
    Mask::LargeCheckerboard,
    Mask::Fields,
    Mask::Diamonds,
    Mask::Meadow,
];
const ALNUM: &[u8] = b"0123456789ABCDEFGHIJKLMNOPQRSTUVWXYZ $%*+-./:";

/// Deterministic pseudo-random input of `len` characters valid for `mode`.
pub fn sample(mode: Mode, len: usize, seed: u64) -> Vec<u8> {
    let mut x = seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1;
    (0..len)
        .map(|_| {
            x ^= x << 13;
            x ^= x >> 7;
            x ^= x << 17;
            match mode {
                Mode::Numeric => b'0' + (x % 10) as u8,
                Mode::Alphanumeric => ALNUM[(x % 45) as usize],
                Mode::Byte => (x % 256) as u8,
            }
        })
        .collect()
}

fn alignment_positions(v: usize, size: usize) -> Vec<usize> {
    if v == 1 {
        return vec![];
    }
    let num_align = v / 7 + 2;
    let step = (v * 8 + num_align * 3 + 5) / (num_align * 4 - 4) * 2;
    let mut pos: Vec<usize> = (0..num_align - 1).map(|i| size - 7 - i * step).collect();
    pos.push(6);
    pos
}

/// Function modules from the geometry of the symbol (finders + separators +
/// format areas, timing, alignment, version information).
fn is_function(v: usize, size: usize, x: usize, y: usize) -> bool {
    let near = |a: usize, b: usize| a.abs_diff(b) <= 2;
    if (x < 9 && y < 9) || (x >= size - 8 && y < 9) || (x < 9 && y >= size - 8) {
        return true;
    }
    if x == 6 || y == 6 {
        return true;
    }
    let align = alignment_positions(v, size);
    for &ay in &align {
        for &ax in &align {
            let overlaps_finder =
                (ax == 6 && ay == 6) || (ax == 6 && ay == size - 7) || (ax == size - 7 && ay == 6);
            if !overlaps_finder && near(x, ax) && near(y, ay) {
                return true;
            }
        }
    }
    v >= 7 && ((x >= size - 11 && y < 6) || (y >= size - 11 && x < 6))
}

fn mask_bit(mask: usize, y: usize, x: usize) -> bool {
    match mask {
        0 => (y + x) % 2 == 0,
        1 => y % 2 == 0,
        2 => x % 3 == 0,
        3 => (y + x) % 3 == 0,
        4 => (y / 2 + x / 3) % 2 == 0,
        5 => (y * x) % 2 + (y * x) % 3 == 0,
        6 => ((y * x) % 2 + (y * x) % 3) % 2 == 0,
        7 => ((y + x) % 2 + (y * x) % 3) % 2 == 0,
        _ => unreachable!(),
    }
}

fn gf_mul(mut a: u8, mut b: u8) -> u8 {
    let mut r = 0;
    while b != 0 {
        if b & 1 != 0 {
            r ^= a;
        }
        let carry = a & 0x80 != 0;
        a <<= 1;
        if carry {
            a ^= 0x1D;
        }
        b >>= 1;
    }
    r
}

fn format_codeword(ecl_bits: u32, mask: u32) -> u32 {
    let data = (ecl_bits << 3) | mask;
    let mut rem = data << 10;
    for i in (0..5).rev() {
        if rem & (1 << (i + 10)) != 0 {
            rem ^= 0x537 << i;
        }
    }
    ((data << 10) | rem) ^ 0x5412
}

#[derive(Debug, PartialEq)]
pub struct Decoded {
    pub ecl: usize,
    pub mask: usize,
    pub mode: Mode,
    pub data: Vec<u8>,
}

/// Decodes `qr` with spec rules only; returns an error describing the first violation.
pub fn decode(qr: &QRCode) -> Result<Decoded, String> {
    let size = qr.size;
    if size < 21 || (size - 17) % 4 != 0 {
        return Err(format!("invalid size {size}"));
    }
    let v = (size - 17) / 4;
    let get = |x: usize, y: usize| qr[y][x].value();

    // Fixed patterns
    for (fx, fy) in [(0, 0), (size - 7, 0), (0, size - 7)] {
        for dy in 0..7 {
            for dx in 0..7 {
                let ring = dx.max(dy).max(6 - dx).max(6 - dy) - 3;
                let expected = ring != 2; // 7x7 dark, 5x5 light, 3x3 dark
                if get(fx + dx, fy + dy) != expected {
                    return Err(format!("finder at ({fx},{fy}) broken"));
                }
            }
        }
    }
    for i in 0..8 {
        // Separators (light) around the three finders
        let seps = [
            (i, 7),
            (7, i),
            (size - 1 - i, 7),
            (size - 8, i),
            (i, size - 8),
            (7, size - 1 - i),
        ];
        if seps.iter().any(|&(x, y)| get(x, y)) {
            return Err(format!("separator broken at index {i}"));
        }
    }
    let align = alignment_positions(v, size);
    for &ay in &align {
        for &ax in &align {
            if (ax == 6 && ay == 6) || (ax == 6 && ay == size - 7) || (ax == size - 7 && ay == 6) {
                continue;
            }
            for dy in 0..5 {
                for dx in 0..5 {
                    let ring = dx.max(dy).max(4 - dx).max(4 - dy);
                    if get(ax + dx - 2, ay + dy - 2) != (ring != 3) {
                        return Err(format!("alignment pattern at ({ax},{ay}) broken"));
                    }
                }
            }
        }
    }
    for i in 8..size - 8 {
        if get(i, 6) != (i % 2 == 0) || get(6, i) != (i % 2 == 0) {
            return Err(format!("timing pattern broken at {i}"));
        }
    }
    if !get(8, size - 8) {
        return Err("dark module missing".into());
    }

    // Format information: both copies must hold the same valid codeword
    let bit = |b: bool, i: usize| u32::from(b) << i;
    let mut f1 = 0;
    let mut f2 = 0;
    for i in 0..=5 {
        f1 |= bit(get(8, i), i);
    }
    f1 |= bit(get(8, 7), 6) | bit(get(8, 8), 7) | bit(get(7, 8), 8);
    for i in 9..15 {
        f1 |= bit(get(14 - i, 8), i);
    }
    for i in 0..8 {
        f2 |= bit(get(size - 1 - i, 8), i);
    }
    for i in 8..15 {
        f2 |= bit(get(8, size - 15 + i), i);
    }
    if f1 != f2 {
        return Err(format!("format copies differ: {f1:015b} vs {f2:015b}"));
    }
    let (ecl, mask) = (0..4)
        .flat_map(|e| (0..8).map(move |m| (e, m)))
        .find(|&(e, m)| format_codeword([1, 0, 3, 2][e], m as u32) == f1)
        .ok_or_else(|| format!("invalid format info {f1:015b}"))?;

    // Version information
    if v >= 7 {
        let mut rem = (v as u32) << 12;
        for i in (0..6).rev() {
            if rem & (1 << (i + 12)) != 0 {
                rem ^= 0x1F25 << i;
            }
        }
        let expected = ((v as u32) << 12) | rem;
        for i in 0..18 {
            let (a, b) = (size - 11 + i % 3, i / 3);
            let e = expected >> i & 1 == 1;
            if get(a, b) != e || get(b, a) != e {
                return Err(format!("version info bit {i} wrong"));
            }
        }
    }

    // Read data modules in zigzag order, unmasking with the ISO formula
    let mut bits = Vec::new();
    let mut right = size - 1;
    loop {
        if right == 6 {
            right = 5;
        }
        for vert in 0..size {
            for j in 0..2 {
                let x = right - j;
                let upward = (right + 1) & 2 == 0;
                let y = if upward { size - 1 - vert } else { vert };
                if !is_function(v, size, x, y) {
                    bits.push(get(x, y) ^ mask_bit(mask, y, x));
                }
            }
        }
        if right < 2 {
            break;
        }
        right -= 2;
    }

    let version = Version::from_n(size);
    let ecl_t = ECLS[ecl];
    let total = version.max_bytes();
    if bits.len() != total * 8 + version.missing_bits() {
        return Err(format!("read {} bits, expected {}", bits.len(), total * 8));
    }
    if bits[total * 8..].iter().any(|&b| b) {
        return Err("non-zero remainder bits".into());
    }
    let codewords: Vec<u8> = bits[..total * 8]
        .chunks(8)
        .map(|c| c.iter().fold(0, |a, &b| (a << 1) | u8::from(b)))
        .collect();

    // De-interleave and check Reed-Solomon syndromes of every block
    let [(c1, s1), (c2, s2)] = hardcode::ecc_to_groups(ecl_t, version);
    let ec_len = (total - hardcode::data_codewords(version, ecl_t)) / (c1 + c2);
    let lens: Vec<usize> = (0..c1).map(|_| s1).chain((0..c2).map(|_| s2)).collect();
    let mut blocks: Vec<Vec<u8>> = vec![Vec::new(); lens.len()];
    let mut it = codewords.iter();
    for i in 0..s1.max(s2) {
        for (b, &l) in lens.iter().enumerate() {
            if i < l {
                blocks[b].push(*it.next().unwrap());
            }
        }
    }
    for _ in 0..ec_len {
        for block in blocks.iter_mut() {
            block.push(*it.next().unwrap());
        }
    }
    let mut alpha = 1u8;
    for k in 0..ec_len {
        for (b, block) in blocks.iter().enumerate() {
            let syndrome = block.iter().fold(0u8, |acc, &c| gf_mul(acc, alpha) ^ c);
            if syndrome != 0 {
                return Err(format!("block {b} syndrome {k} = {syndrome}"));
            }
        }
        alpha = gf_mul(alpha, 2);
    }
    let data: Vec<u8> = blocks
        .iter()
        .zip(&lens)
        .flat_map(|(b, &l)| b[..l].iter().copied())
        .collect();

    // Parse the bitstream
    let mut pos = 0;
    let read = |pos: &mut usize, n: usize| -> Result<usize, String> {
        if *pos + n > data.len() * 8 {
            return Err("bitstream overrun".into());
        }
        let mut r = 0;
        for _ in 0..n {
            r = (r << 1) | usize::from(data[*pos / 8] >> (7 - *pos % 8) & 1);
            *pos += 1;
        }
        Ok(r)
    };
    let mode = match read(&mut pos, 4)? {
        0b0001 => Mode::Numeric,
        0b0010 => Mode::Alphanumeric,
        0b0100 => Mode::Byte,
        m => return Err(format!("unsupported mode indicator {m:04b}")),
    };
    let range = usize::from(v >= 10) + usize::from(v >= 27);
    let cci = match mode {
        Mode::Numeric => [10, 12, 14][range],
        Mode::Alphanumeric => [9, 11, 13][range],
        Mode::Byte => [8, 16, 16][range],
    };
    let count = read(&mut pos, cci)?;
    let mut out = Vec::with_capacity(count);
    match mode {
        Mode::Numeric => {
            let mut left = count;
            while left > 0 {
                let digits = left.min(3);
                let n = read(&mut pos, [0, 4, 7, 10][digits])?;
                if n >= 10usize.pow(digits as u32) {
                    return Err(format!("numeric group {n} too large"));
                }
                out.extend(format!("{n:0digits$}").bytes());
                left -= digits;
            }
        }
        Mode::Alphanumeric => {
            let mut left = count;
            while left > 0 {
                if left >= 2 {
                    let n = read(&mut pos, 11)?;
                    if n >= 45 * 45 {
                        return Err(format!("alphanumeric pair {n} too large"));
                    }
                    out.extend([ALNUM[n / 45], ALNUM[n % 45]]);
                    left -= 2;
                } else {
                    let n = read(&mut pos, 6)?;
                    out.push(*ALNUM.get(n).ok_or("alphanumeric char too large")?);
                    left -= 1;
                }
            }
        }
        Mode::Byte => {
            for _ in 0..count {
                out.push(read(&mut pos, 8)? as u8);
            }
        }
    }

    // Terminator (up to 4 zero bits), zero bits to the byte boundary, then 0xEC/0x11 padding
    let end = data.len() * 8;
    let term = (end - pos).min(4);
    if read(&mut pos, term)? != 0 {
        return Err("non-zero terminator".into());
    }
    let to_byte = (8 - pos % 8) % 8;
    if read(&mut pos, to_byte)? != 0 {
        return Err("non-zero bit padding".into());
    }
    for (i, &b) in data[pos / 8..].iter().enumerate() {
        if b != [0xEC, 0x11][i % 2] {
            return Err(format!("pad byte {i} is {b:#x}"));
        }
    }

    Ok(Decoded {
        ecl,
        mask,
        mode,
        data: out,
    })
}

fn version(v: usize) -> Version {
    Version::from_n(17 + 4 * v)
}

/// Largest length accepted by `Version::get` for the exact version.
fn capacity(mode: Mode, ecl: ECL, v: usize) -> usize {
    let mut len = 0;
    while Version::get(mode, ecl, len + 1).map(|x| x as usize + 1) == Some(v)
        || Version::get(mode, ecl, len + 1).map_or(false, |x| (x as usize + 1) < v)
    {
        len += 1;
    }
    len
}

#[test]
fn roundtrip_every_version_ecl_mode_and_mask() {
    for v in 1..=40 {
        for (e, &ecl) in ECLS.iter().enumerate() {
            let cap_mode = MODES[(v + e) % 3];
            let cap = capacity(cap_mode, ecl, v);
            let other_mode = MODES[(v + e + 1) % 3];
            let other_len = ((v * 13 + e) % 20).min(capacity(other_mode, ecl, v));
            let cases = [(cap_mode, cap), (other_mode, other_len)];
            for (i, &(mode, len)) in cases.iter().enumerate() {
                let m = (v * 3 + e * 5 + i) % 8;
                let input = sample(mode, len, (v * 100 + e * 10 + i) as u64);
                let qr = QRBuilder::new(input.clone())
                    .ecl(ecl)
                    .mode(mode)
                    .version(version(v))
                    .mask(MASKS[m])
                    .build()
                    .unwrap();
                let decoded = decode(&qr)
                    .unwrap_or_else(|err| panic!("v{v} {ecl} {mode:?} len {len} mask {m}: {err}"));
                assert_eq!(
                    decoded,
                    Decoded {
                        ecl: e,
                        mask: m,
                        mode,
                        data: input
                    },
                    "v{v} {ecl} {mode:?} len {len} mask {m}"
                );
            }
        }
    }
}

#[test]
fn roundtrip_every_mask_small_versions() {
    for v in 1..=10 {
        for (m, &mask) in MASKS.iter().enumerate() {
            let input = sample(Mode::Byte, v * 3, (v * 8 + m) as u64);
            let qr = QRBuilder::new(input.clone())
                .ecl(ECL::M)
                .version(version(v))
                .mask(mask)
                .build()
                .unwrap();
            let decoded = decode(&qr).unwrap();
            assert_eq!((decoded.mask, decoded.data), (m, input), "v{v} mask {m}");
        }
    }
}

#[test]
fn roundtrip_automatic_parameters() {
    for (i, text) in [
        "",
        "0",
        "01234567",
        "HELLO WORLD",
        "https://example.com/",
        "Hello, World! 🚀",
        "fast_qr is a QR code generator written in Rust",
    ]
    .iter()
    .enumerate()
    {
        let qr = QRBuilder::new(*text).build().unwrap();
        let decoded = decode(&qr).unwrap_or_else(|err| panic!("{text:?}: {err}"));
        assert_eq!(decoded.data, text.as_bytes(), "case {i}");
        assert_eq!(decoded.ecl, 2, "default ECL is Q");
        assert_eq!(Some(decoded.mask), qr.mask.map(|m| m as usize));
    }
}

#[test]
fn reader_detects_corruption() {
    let base = QRBuilder::new("HELLO WORLD")
        .ecl(ECL::Q)
        .version(Version::V02)
        .mask(Mask::Diamonds)
        .build()
        .unwrap();
    assert!(decode(&base).is_ok());

    let mut flips = 0;
    for y in 0..base.size {
        for x in 0..base.size {
            let mut qr = base.clone();
            qr[y][x].toggle();
            assert!(decode(&qr).is_err(), "flip at ({x},{y}) not detected");
            flips += 1;
        }
    }
    assert_eq!(flips, 25 * 25);
}
