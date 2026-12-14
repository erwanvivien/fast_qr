//! Matrix helpers functions
#![deny(unsafe_code)]
#![warn(missing_docs)]

use crate::module::Module;
use crate::QRCode;

/// Environment variable that selects the terminal output style:
/// `ascii` or `unicode`. Any other value, or no value, uses platform
/// detection (see [`TerminalStyle::detect`]).
pub const TERMINAL_STYLE_ENV: &str = "FAST_QR_TERMINAL";

/// Characters used to render a QR code in a terminal
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TerminalStyle {
    /// `#` and spaces, one module per line and two columns per module
    Ascii,
    /// Unicode half blocks (`█`, `▀`, `▄`), two modules per line
    Unicode,
}

impl TerminalStyle {
    /// Picks the style from the value of [`TERMINAL_STYLE_ENV`]: `ascii` or
    /// `unicode` select that style, anything else falls back to
    /// [`TerminalStyle::detect`].
    pub fn from_env_value(value: Option<&str>) -> Self {
        match value {
            Some("ascii") => TerminalStyle::Ascii,
            Some("unicode") => TerminalStyle::Unicode,
            _ => TerminalStyle::detect(),
        }
    }

    /// Default style for the target platform.
    ///
    /// Windows consoles may render Unicode block characters with a width of
    /// two columns (e.g. with East Asian code pages, even under
    /// `chcp 65001`), so Windows defaults to ASCII.
    #[cfg(windows)]
    pub fn detect() -> Self {
        TerminalStyle::Ascii
    }

    /// Default style for the target platform.
    #[cfg(not(windows))]
    pub fn detect() -> Self {
        TerminalStyle::Unicode
    }
}

/// Renders the matrix for terminal output, in the style selected by
/// [`TERMINAL_STYLE_ENV`] or detected for the platform.
pub fn print_matrix_for_terminal(qr: &QRCode) -> String {
    let value = std::env::var(TERMINAL_STYLE_ENV).ok();
    match TerminalStyle::from_env_value(value.as_deref()) {
        TerminalStyle::Ascii => print_matrix_with_margin_ascii(qr),
        TerminalStyle::Unicode => print_matrix_with_margin(qr),
    }
}

/// Used to print a ` ` (space)
const EMPTY: char = ' ';
/// Used to print a `█`
const BLOCK: char = '█';
/// Used to print a `▀`
const TOP: char = '▀';
/// Used to print a `▄`
const BOTTOM: char = '▄';

/// Helper to print two lines at the same time, appended to `out`
fn push_line(out: &mut String, line1: &[Module], line2: &[Module], size: usize) {
    for (top, bottom) in line1[..size].iter().zip(&line2[..size]) {
        out.push(match (top.value(), bottom.value()) {
            (true, true) => EMPTY,
            (true, false) => BOTTOM,
            (false, true) => TOP,
            (false, false) => BLOCK,
        });
    }
}

/// Prints a matrix with margins
pub fn print_matrix_with_margin(qr: &QRCode) -> String {
    const LIGHT_LINE: [Module; 177] = [Module::empty(false); 177];
    const DARK_LINE: [Module; 177] = [Module::empty(true); 177];

    // Every character takes 3 bytes in UTF-8: `size + 2` per line, plus
    // `\n`, on `(size + 1) / 2 + 1` lines (`size` is odd)
    let lines = (qr.size + 1) / 2 + 1;
    let mut out = String::with_capacity(lines * ((qr.size + 2) * 3 + 1));

    out.push(BOTTOM);
    push_line(&mut out, &DARK_LINE, &LIGHT_LINE, qr.size);
    out.push(BOTTOM);
    out.push('\n');

    // Black background
    for i in (0..qr.size - 1).step_by(2) {
        out.push(BLOCK);
        push_line(&mut out, &qr[i], &qr[i + 1], qr.size);
        out.push(BLOCK);
        out.push('\n');
    }

    out.push(BLOCK);
    push_line(&mut out, &qr[qr.size - 1], &LIGHT_LINE, qr.size);
    out.push(BLOCK);

    out
}

/// Used to print a light module in ASCII mode (two columns per module)
const ASCII_LIGHT: &str = "##";
/// Used to print a dark module in ASCII mode (two columns per module)
const ASCII_DARK: &str = "  ";

/// Prints a matrix with margins using only ASCII characters.
///
/// Each module takes one line and two columns, so the output does not depend
/// on how wide the terminal renders Unicode block characters (some Windows
/// consoles render `█`, `▀` and `▄` as two columns wide).
pub fn print_matrix_with_margin_ascii(qr: &QRCode) -> String {
    let width = (qr.size + 2) * ASCII_LIGHT.len();
    let mut out = String::with_capacity((width + 1) * (qr.size + 2));

    let margin = ASCII_LIGHT.repeat(qr.size + 2);
    out.push_str(&margin);
    out.push('\n');

    for i in 0..qr.size {
        out.push_str(ASCII_LIGHT);
        for module in &qr[i][..qr.size] {
            out.push_str(if module.value() {
                ASCII_DARK
            } else {
                ASCII_LIGHT
            });
        }
        out.push_str(ASCII_LIGHT);
        out.push('\n');
    }

    out.push_str(&margin);

    out
}

#[cfg(test)]
use crate::{compact::CompactQR, Version};

/// Convert a vector of u8 to it's representation in bits
///
/// If bits are required by the QR code (referring to 8.6 of the spec), they are added to the end of the vector.
///
/// ## Example
/// { 101 } => "01100101"
#[cfg(test)]
pub fn binary_to_binarystring_version(binary: &[u8], version: Version) -> CompactQR {
    let max = version.max_bytes() * 8;
    CompactQR::from_array(binary, max + version.missing_bits())
}
