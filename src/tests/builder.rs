//! Building a QR code with a forced mode.

use crate::qr::QRCodeError;
use crate::tests::roundtrip::decode;
use crate::{Mode, QRBuilder, ECL};

#[test]
fn forced_numeric_mode_with_letters_is_an_error() {
    let res = QRBuilder::new("abc").mode(Mode::Numeric).build();
    assert!(matches!(res, Err(QRCodeError::SpecifiedMode)));
}

#[test]
fn forced_alphanumeric_mode_with_lowercase_is_an_error() {
    let res = QRBuilder::new("hello").mode(Mode::Alphanumeric).build();
    assert!(matches!(res, Err(QRCodeError::SpecifiedMode)));
}

#[test]
fn forced_mode_that_fits_still_works() {
    for (input, mode) in [
        ("0123", Mode::Numeric),
        ("0123", Mode::Alphanumeric),
        ("0123", Mode::Byte),
        ("AB-12", Mode::Alphanumeric),
        ("hello", Mode::Byte),
    ] {
        let qr = QRBuilder::new(input).mode(mode).build().unwrap();
        assert_eq!(
            decode(&qr).unwrap().data,
            input.as_bytes(),
            "{input} {mode:?}"
        );
    }
}

#[test]
fn qrcode_error_messages() {
    assert_eq!(
        QRCodeError::SpecifiedMode.to_string(),
        "Data cannot be encoded in the specified mode"
    );
}

#[test]
fn ecl_used_by_default_is_quartile() {
    let qr = QRBuilder::new("x").build().unwrap();
    assert_eq!(decode(&qr).unwrap().ecl, 2);
    assert!(matches!(qr.ecl, Some(ECL::Q)));
}
