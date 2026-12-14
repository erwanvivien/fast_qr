//! Checks every hardcoded table against values recomputed from the definitions
//! in ISO/IEC 18004 (geometry, BCH codes, Galois field), so a typo in any table
//! is caught without relying on another implementation.

use crate::datamasking::Mask;
use crate::encode::Mode;
use crate::hardcode;
use crate::{Version, ECL};

const ECLS: [ECL; 4] = [ECL::L, ECL::M, ECL::Q, ECL::H];
const MODES: [Mode; 3] = [Mode::Numeric, Mode::Alphanumeric, Mode::Byte];

fn versions() -> impl Iterator<Item = (usize, Version)> {
    (1..=40).map(|v| (v, Version::from_n(17 + 4 * v)))
}

/// Number of modules available for data + EC codewords (incl. remainder bits).
fn raw_data_modules(v: usize) -> usize {
    let mut result = (16 * v + 128) * v + 64;
    if v >= 2 {
        let num_align = v / 7 + 2;
        result -= (25 * num_align - 10) * num_align - 55;
        if v >= 7 {
            result -= 36;
        }
    }
    result
}

#[test]
fn total_codewords_and_remainder_bits_match_geometry() {
    for (v, version) in versions() {
        assert_eq!(version.size(), 17 + 4 * v);
        assert_eq!(
            version.max_bytes(),
            raw_data_modules(v) / 8,
            "v{v} total codewords"
        );
        assert_eq!(
            version.missing_bits(),
            raw_data_modules(v) % 8,
            "v{v} remainder bits"
        );
    }
}

#[test]
fn block_structure_adds_up() {
    for (v, version) in versions() {
        for ecl in ECLS {
            let [(c1, s1), (c2, s2)] = hardcode::ecc_to_groups(ecl, version);
            let ec_per_block = hardcode::get_polynomial(version, ecl).len() - 1;
            let blocks = c1 + c2;
            let data = c1 * s1 + c2 * s2;

            assert_eq!(data, hardcode::data_codewords(version, ecl), "v{v} {ecl}");
            assert_eq!(
                data + blocks * ec_per_block,
                version.max_bytes(),
                "v{v} {ecl}"
            );
            if c2 > 0 {
                assert_eq!(s2, s1 + 1, "v{v} {ecl}: group 2 blocks are one longer");
            }
        }
    }
}

#[test]
fn ec_levels_are_ordered() {
    for (v, version) in versions() {
        let d: Vec<_> = ECLS
            .iter()
            .map(|&e| hardcode::data_codewords(version, e))
            .collect();
        assert!(d[0] > d[1] && d[1] > d[2] && d[2] > d[3], "v{v}: {d:?}");
    }
}

/// GF(256) multiplication with the QR polynomial 0x11D.
fn gf_mul(mut a: u8, mut b: u8) -> u8 {
    let mut r = 0u8;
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

#[test]
fn generator_polynomials_match_definition() {
    // g(x) = (x - a^0)(x - a^1)...(x - a^(n-1)); the table stores exponents.
    let mut exp = [0u8; 255];
    let mut x = 1u8;
    for e in exp.iter_mut() {
        *e = x;
        x = gf_mul(x, 2);
    }
    let log = |c: u8| exp.iter().position(|&e| e == c).unwrap() as u8;

    for (v, version) in versions() {
        for ecl in ECLS {
            let table = hardcode::get_polynomial(version, ecl);
            let n = table.len() - 1;
            let mut g = vec![1u8]; // coefficients, highest degree first
            for &root in &exp[..n] {
                let mut next = vec![0u8; g.len() + 1];
                for (j, &c) in g.iter().enumerate() {
                    next[j] ^= c;
                    next[j + 1] ^= gf_mul(c, root);
                }
                g = next;
            }
            let expected: Vec<u8> = g.iter().map(|&c| log(c)).collect();
            assert_eq!(table, &expected[..], "v{v} {ecl}");
        }
    }
}

fn bch_remainder(data: u32, data_bits: u32, generator: u32, gen_degree: u32) -> u32 {
    let mut rem = data << gen_degree;
    for i in (0..data_bits).rev() {
        if rem & (1 << (i + gen_degree)) != 0 {
            rem ^= generator << i;
        }
    }
    rem
}

#[test]
fn version_information_is_bch_18_6() {
    for (v, version) in versions() {
        let expected = if v < 7 {
            0
        } else {
            ((v as u32) << 12) | bch_remainder(v as u32, 6, 0x1F25, 12)
        };
        assert_eq!(version.information(), expected, "v{v}");
    }
}

#[test]
fn format_information_is_bch_15_5_masked() {
    let masks = [
        Mask::Checkerboard,
        Mask::HorizontalLines,
        Mask::VerticalLines,
        Mask::DiagonalLines,
        Mask::LargeCheckerboard,
        Mask::Fields,
        Mask::Diamonds,
        Mask::Meadow,
    ];
    for (ecl, bits) in [(ECL::L, 1u32), (ECL::M, 0), (ECL::Q, 3), (ECL::H, 2)] {
        for (m, &mask) in masks.iter().enumerate() {
            let data = (bits << 3) | m as u32;
            let expected = ((data << 10) | bch_remainder(data, 5, 0x537, 10)) ^ 0x5412;
            assert_eq!(
                u32::from(hardcode::ecm_to_format_information(ecl, mask)),
                expected,
                "{ecl} mask {m}"
            );
        }
    }
}

#[test]
fn alignment_pattern_positions() {
    for (v, version) in versions() {
        let expected: Vec<usize> = if v == 1 {
            vec![]
        } else {
            let num_align = v / 7 + 2;
            let step = (v * 8 + num_align * 3 + 5) / (num_align * 4 - 4) * 2;
            let mut pos: Vec<usize> = (0..num_align - 1)
                .map(|i| version.size() - 7 - i * step)
                .collect();
            pos.push(6);
            pos.reverse();
            pos
        };
        assert_eq!(version.alignment_patterns_grid(), &expected[..], "v{v}");
    }
}

/// Bits needed to encode `len` characters in `mode` (excluding mode + CCI).
fn payload_bits(mode: Mode, len: usize) -> usize {
    match mode {
        Mode::Numeric => 10 * (len / 3) + [0, 4, 7][len % 3],
        Mode::Alphanumeric => 11 * (len / 2) + 6 * (len % 2),
        Mode::Byte => 8 * len,
    }
}

fn capacity(mode: Mode, ecl: ECL, version: Version) -> usize {
    let available = hardcode::data_bits(version, ecl) - 4 - hardcode::cci_bits(version, mode);
    let mut len = 0;
    while payload_bits(mode, len + 1) <= available {
        len += 1;
    }
    len
}

#[test]
fn cci_bits_match_table_3() {
    for (v, version) in versions() {
        let range = usize::from(v >= 10) + usize::from(v >= 27);
        assert_eq!(
            hardcode::cci_bits(version, Mode::Numeric),
            [10, 12, 14][range]
        );
        assert_eq!(
            hardcode::cci_bits(version, Mode::Alphanumeric),
            [9, 11, 13][range]
        );
        assert_eq!(hardcode::cci_bits(version, Mode::Byte), [8, 16, 16][range]);
    }
}

#[test]
fn version_selection_matches_capacity() {
    for mode in MODES {
        for ecl in ECLS {
            let mut min_len = 0;
            for (v, version) in versions() {
                let cap = capacity(mode, ecl, version);
                for len in [min_len, (min_len + cap) / 2, cap] {
                    let got = Version::get(mode, ecl, len).map(|v| v as usize + 1);
                    assert_eq!(got, Some(v), "{mode:?} {ecl} len {len}");
                }
                min_len = cap + 1;
            }
            assert_eq!(Version::get(mode, ecl, min_len).map(|v| v as usize), None);
        }
    }
}

#[test]
fn largest_capacities_match_published_values() {
    // https://en.wikipedia.org/wiki/QR_code#Information_capacity (version 40-L)
    assert_eq!(capacity(Mode::Numeric, ECL::L, Version::V40), 7089);
    assert_eq!(capacity(Mode::Alphanumeric, ECL::L, Version::V40), 4296);
    assert_eq!(capacity(Mode::Byte, ECL::L, Version::V40), 2953);
}
