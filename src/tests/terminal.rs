#[test]
fn ascii_output_matches_matrix() {
    use crate::QRBuilder;

    let qrcode = QRBuilder::new("https://example.com/").build().unwrap();
    let out = crate::helpers::print_matrix_with_margin_ascii(&qrcode);

    assert!(out.is_ascii());

    let lines: Vec<&str> = out.split('\n').collect();
    assert_eq!(lines.len(), qrcode.size + 2);

    let margin = "##".repeat(qrcode.size + 2);
    assert_eq!(lines[0], margin);
    assert_eq!(lines[qrcode.size + 1], margin);

    for (row, line) in lines[1..=qrcode.size].iter().enumerate() {
        let cells = line.as_bytes().chunks(2).collect::<Vec<_>>();
        assert_eq!(cells.len(), qrcode.size + 2);
        assert_eq!(cells[0], b"##");
        assert_eq!(cells[qrcode.size + 1], b"##");

        for col in 0..qrcode.size {
            let expected: &[u8] = if qrcode[row][col].value() {
                b"  "
            } else {
                b"##"
            };
            assert_eq!(cells[col + 1], expected, "row {row}, col {col}");
        }
    }
}

#[cfg(not(all(target_arch = "wasm32", feature = "wasm-bindgen")))]
#[test]
fn to_str_uses_selected_style() {
    use crate::helpers::{
        print_matrix_with_margin, print_matrix_with_margin_ascii, TerminalStyle, TERMINAL_STYLE_ENV,
    };
    use crate::QRBuilder;

    let qrcode = QRBuilder::new("https://example.com/").build().unwrap();
    let out = qrcode.to_str();

    let value = std::env::var(TERMINAL_STYLE_ENV).ok();
    match TerminalStyle::from_env_value(value.as_deref()) {
        TerminalStyle::Ascii => assert_eq!(out, print_matrix_with_margin_ascii(&qrcode)),
        TerminalStyle::Unicode => assert_eq!(out, print_matrix_with_margin(&qrcode)),
    }
}

#[test]
fn style_detection() {
    use crate::helpers::TerminalStyle;

    #[cfg(windows)]
    assert_eq!(TerminalStyle::detect(), TerminalStyle::Ascii);
    #[cfg(not(windows))]
    assert_eq!(TerminalStyle::detect(), TerminalStyle::Unicode);
}

#[test]
fn style_from_env_value() {
    use crate::helpers::TerminalStyle;

    assert_eq!(
        TerminalStyle::from_env_value(Some("ascii")),
        TerminalStyle::Ascii
    );
    assert_eq!(
        TerminalStyle::from_env_value(Some("unicode")),
        TerminalStyle::Unicode
    );

    for value in [None, Some(""), Some("1"), Some("ASCII"), Some("other")] {
        assert_eq!(
            TerminalStyle::from_env_value(value),
            TerminalStyle::detect()
        );
    }
}
