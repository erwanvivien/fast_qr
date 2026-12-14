//! Tests ported from the `qrcode` 0.14.1 and `qr_code` 2.0 crates (MIT/Apache-2.0).
//! Expected values are copied verbatim from their test suites; no dependency on them.
#![allow(clippy::unusual_byte_groupings)] // groupings show field boundaries, as upstream

use super::qrcode_fixtures as fx;
use crate::compact::CompactQR;
use crate::datamasking::{self, Mask};
use crate::module::ModuleType;
use crate::{
    default, encode, hardcode, placement, polynomials, Mode, QRBuilder, QRCode, Version, ECL,
};

/// Compare a fast_qr matrix with a qrcode debug string. '?' cells are skipped,
/// '#'/'*' = dark, '.'/'-' = light. If `types`, also checks that '-'/'*'/'?' are data
/// modules in fast_qr and '#'/'.' are function modules (only valid for unmasked canvases).
fn check(qr: &QRCode, expected: &str, types: bool, skip_unknown_type: bool) -> Vec<String> {
    let mut errs = vec![];
    let rows: Vec<&str> = expected.lines().collect();
    assert_eq!(rows.len(), qr.size, "size");
    for (y, row) in rows.iter().enumerate() {
        for (x, c) in row.chars().enumerate() {
            let m = qr[y][x];
            let is_data = m.module_type() == ModuleType::Data;
            match c {
                '?' => {
                    if types && !skip_unknown_type && !is_data {
                        errs.push(format!(
                            "({x},{y}) expected data, got {:?}",
                            m.module_type()
                        ))
                    }
                    continue;
                }
                '#' | '*' | '.' | '-' => {
                    let dark = c == '#' || c == '*';
                    if m.value() != dark {
                        errs.push(format!(
                            "({x},{y}) expected {c}, got {}",
                            if m.value() { "dark" } else { "light" }
                        ))
                    }
                    if types && ((c == '-' || c == '*') != is_data) {
                        errs.push(format!("({x},{y}) '{c}' but type {:?}", m.module_type()))
                    }
                }
                _ => unreachable!(),
            }
        }
    }
    errs
}
fn assert_ok(name: &str, errs: Vec<String>) {
    assert!(
        errs.is_empty(),
        "{name}: {} mismatches, first: {:?}",
        errs.len(),
        &errs[..errs.len().min(5)]
    );
}

// ---------- qrcode::lib tests ----------
#[test]
fn qrcode_annex_i_forced_mask() {
    // ISO/IEC 18004 Annex I: "01234567", V1-M. The expected symbol uses mask 010 (VerticalLines).
    let qr = QRBuilder::new("01234567")
        .ecl(ECL::M)
        .version(Version::V01)
        .mask(Mask::VerticalLines)
        .build()
        .unwrap();
    assert_ok("annex_i", check(&qr, fx::TEST_ANNEX_I_QR, false, false));
}

// ---------- qrcode::ec tests (Reed-Solomon) ----------
fn rs(data: &[u8], v: Version, e: ECL) -> Vec<u8> {
    let g = hardcode::get_polynomial(v, e);
    let d = polynomials::division(data, g);
    d[256 - g.len()..255].to_vec()
}
#[test]
fn qrcode_poly_mod_1() {
    assert_eq!(
        rs(
            b" [\x0bx\xd1r\xdcMC@\xec\x11\xec\x11\xec\x11",
            Version::V01,
            ECL::M
        ),
        b"\xc4#'w\xeb\xd7\xe7\xe2]\x17"
    );
}
#[test]
fn qrcode_poly_mod_2() {
    assert_eq!(
        rs(b" [\x0bx\xd1r\xdcMC@\xec\x11\xec", Version::V01, ECL::Q),
        b"\xa8H\x16R\xd96\x9c\x00.\x0f\xb4z\x10"
    );
}
#[test]
fn qrcode_poly_mod_3() {
    assert_eq!(
        rs(b"CUF\x86W&U\xc2w2\x06\x12\x06g&", Version::V05, ECL::Q),
        b"\xd5\xc7\x0b-s\xf7\xf1\xdf\xe5\xf8\x9au\x9aoV\xa1o'"
    );
}

// ---------- qrcode::bits tests ----------
fn segment(f: fn(&mut CompactQR, &[u8], usize), input: &[u8], cci: usize) -> Vec<u8> {
    let mut c = CompactQR::with_len(1024);
    f(&mut c, input, cci);
    let n = (c.len() + 7) / 8;
    c.get_data()[..n].to_vec()
}
#[test]
fn qrcode_iso_18004_2006_numeric_example_1() {
    assert_eq!(
        segment(encode::encode_numeric, b"01234567", 10),
        vec![
            0b0001_0000,
            0b001000_00,
            0b00001100,
            0b01010110,
            0b01_100001,
            0b1__0000000
        ]
    );
}
#[test]
fn qrcode_iso_18004_2000_numeric_example_2() {
    assert_eq!(
        segment(encode::encode_numeric, b"0123456789012345", 10),
        vec![
            0b0001_0000,
            0b010000_00,
            0b00001100,
            0b01010110,
            0b01_101010,
            0b0110_1110,
            0b000101_00,
            0b11101010,
            0b0101__0000
        ]
    );
}
#[test]
fn qrcode_iso_18004_2006_alphanumeric_example() {
    assert_eq!(
        segment(encode::encode_alphanumeric, b"AC-42", 9),
        vec![
            0b0010_0000,
            0b00101_001,
            0b11001110,
            0b11100111,
            0b001_00001,
            0b0__0000000
        ]
    );
}
#[test]
fn qrcode_finish_hello_world() {
    let c = encode::encode(b"HELLO WORLD", ECL::Q, Mode::Alphanumeric, Version::V01);
    assert_eq!(
        &c.get_data()[..13],
        &[
            0b00100000, 0b01011011, 0b00001011, 0b01111000, 0b11010001, 0b01110010, 0b11011100,
            0b01001101, 0b01000011, 0b01000000, 0b11101100, 0b00010001, 0b11101100
        ]
    );
}

// ---------- qrcode::canvas tests ----------
#[test]
fn qrcode_all_functional_patterns_v2() {
    assert_ok(
        "functional v2",
        check(
            &default::create_matrix(Version::V02),
            fx::TEST_ALL_FUNCTIONAL_PATTERNS_QR,
            true,
            false,
        ),
    );
}
#[test]
fn qrcode_alignment_patterns_v3() {
    assert_ok(
        "align v3",
        check(
            &default::create_matrix(Version::V03),
            fx::TEST_DRAW_ALIGNMENT_PATTERNS_3,
            true,
            true,
        ),
    );
}
#[test]
fn qrcode_alignment_patterns_v7() {
    assert_ok(
        "align v7",
        check(
            &default::create_matrix(Version::V07),
            fx::TEST_DRAW_ALIGNMENT_PATTERNS_7,
            true,
            true,
        ),
    );
}
#[test]
fn qrcode_timing_patterns_v1() {
    assert_ok(
        "timing",
        check(
            &default::create_matrix(Version::V01),
            fx::TEST_DRAW_TIMING_PATTERNS_QR,
            true,
            true,
        ),
    );
}
#[test]
fn qrcode_version_info_v7() {
    assert_ok(
        "version info v7",
        check(
            &default::create_matrix(Version::V07),
            fx::TEST_DRAW_VERSION_INFO_7,
            true,
            true,
        ),
    );
}
#[test]
fn qrcode_reserved_format_info_v1() {
    assert_ok(
        "reserved format",
        check(
            &default::create_matrix(Version::V01),
            fx::TEST_DRAW_RESERVED_FORMAT_INFO_PATTERNS_QR,
            true,
            true,
        ),
    );
}
#[test]
fn qrcode_format_info_l_large_checkerboard() {
    let mut qr = default::create_matrix(Version::V01);
    default::create_matrix_format_info(&mut qr, ECL::L, Mask::LargeCheckerboard);
    assert_ok(
        "format info",
        check(&qr, fx::TEST_DRAW_FORMAT_INFO_PATTERNS_QR, false, false),
    );
}
#[test]
fn qrcode_apply_mask_checkerboard_v1() {
    let mut qr = default::create_matrix(Version::V01);
    default::create_matrix_format_info(&mut qr, ECL::L, Mask::Checkerboard);
    datamasking::mask(&mut qr, Mask::Checkerboard);
    assert_ok(
        "apply mask",
        check(&qr, fx::TEST_APPLY_MASK_QR, false, false),
    );
}
#[test]
fn qrcode_draw_data_v2() {
    let data = b"\x92I$".repeat(15);
    let mut buf = data.clone();
    buf.resize(64, 0);
    let mut qr = default::create_matrix(Version::V02);
    placement::test_place_on_matrix_data(&mut qr, &CompactQR::from_array(&buf, 44 * 8 + 7));
    assert_ok("draw data v2", check(&qr, fx::TEST_QR_2, true, false));
}
#[test]
fn qrcode_data_module_order_v1() {
    // qrcode DataModuleIter::test_qr: first coordinates (x, y) of the zigzag for V1
    // qrcode's list filtered to non-function modules: x=20/19 go up to y=9, then x=18/17 go down from y=9
    let expected = [
        (20, 20),
        (19, 20),
        (20, 19),
        (19, 19),
        (20, 18),
        (19, 18),
        (20, 9),
        (19, 9),
        (18, 9),
        (17, 9),
        (18, 10),
    ];
    let idx = [0usize, 1, 2, 3, 4, 5, 22, 23, 24, 25, 26];
    for (k, &(ex, ey)) in idx.iter().zip(expected.iter()) {
        let mut buf = vec![0u8; 32];
        buf[k / 8] = 0x80 >> (k % 8);
        let mut qr = default::create_matrix(Version::V01);
        placement::test_place_on_matrix_data(&mut qr, &CompactQR::from_array(&buf, 26 * 8));
        let dark: Vec<_> = (0..21)
            .flat_map(|y| (0..21).map(move |x| (x, y)))
            .filter(|&(x, y)| qr[y][x].module_type() == ModuleType::Data && qr[y][x].value())
            .collect();
        assert_eq!(dark, vec![(ex, ey)], "bit {k}");
    }
}

// ---------- qr_code tests ----------
#[test]
fn qr_code_with_version_v1_h() {
    let qr = QRBuilder::new("test")
        .version(Version::V01)
        .ecl(ECL::H)
        .build()
        .unwrap();
    assert_eq!(qr.size, 21);
    assert_eq!(qr.version.map(|v| v as usize), Some(Version::V01 as usize));
}

#[test]
fn qr_code_very_large_input_is_rejected() {
    // qr_code::test_very_large_input: a 10 MiB input must be rejected without hanging.
    let data = b"aGVsbG8gd29ybGQ=".repeat(10 * 1024 * 1024 / 16 + 1);
    let t = std::time::Instant::now();
    assert!(QRBuilder::new(data).build().is_err());
    assert!(t.elapsed().as_secs() < 5, "took {:?}", t.elapsed());
}

#[test]
fn qr_code_empty_input() {
    // qr_code::test_empty
    let qr = QRBuilder::new("").build().unwrap();
    assert_eq!(qr.size, 21);
}
