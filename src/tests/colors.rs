//! Hex color parsing used by the wasm bindings.

#[test]
fn parse_hex_color_accepts_valid_colors() {
    use crate::convert::parse_hex_color;
    assert_eq!(parse_hex_color("#000000"), Some([0, 0, 0, 255]));
    assert_eq!(parse_hex_color("ff8000"), Some([255, 128, 0, 255]));
    assert_eq!(parse_hex_color("#FF800080"), Some([255, 128, 0, 128]));
}

#[test]
fn parse_hex_color_rejects_invalid_colors() {
    use crate::convert::parse_hex_color;
    for bad in [
        "", "#", "red", "#zz0000", "#12345", "#1234567", "#ééé", "#€€", "#+1+2+3",
    ] {
        assert_eq!(parse_hex_color(bad), None, "{bad:?}");
    }
}
