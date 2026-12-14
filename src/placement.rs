//! Places data on a matrix
#![deny(unsafe_code)]
#![warn(missing_docs)]

use crate::compact::CompactQR;
use crate::datamasking::Mask;
use crate::encode::Mode;

use crate::module::ModuleType;
use crate::{datamasking, default, encode, polynomials, score, QRCode};
use crate::{Version, ECL};
use core::iter::Rev;
use core::ops::Range;

pub enum BiRange {
    Forward(Range<usize>),
    Backwards(Rev<Range<usize>>),
}

impl Iterator for BiRange {
    type Item = usize;
    fn next(&mut self) -> Option<usize> {
        match self {
            BiRange::Forward(range) => range.next(),
            BiRange::Backwards(range) => range.next(),
        }
    }
}

#[cfg(test)]
pub fn test_place_on_matrix_data(qr: &mut QRCode, structure_as_binarystring: &CompactQR) {
    place_on_matrix_data(qr, structure_as_binarystring);
}

/// Places the data on the matrix
pub fn place_on_matrix_data(qr: &mut QRCode, structure_as_binarystring: &CompactQR) {
    let structure_bytes_tmp = structure_as_binarystring.get_data();

    let mut rev = true;
    let mut idx = 0;

    // 0, 2, 4, 7, 9, .., N (skipping 6)
    for x in (0..6).chain(7..qr.size).rev().step_by(2) {
        let y_range = if rev {
            BiRange::Backwards((0..qr.size).rev())
        } else {
            BiRange::Forward(0..qr.size)
        };

        for y in y_range {
            if qr[y][x].module_type() == ModuleType::Data {
                let c = structure_bytes_tmp[idx / 8] & (1 << (7 - idx % 8));
                idx += 1;
                qr[y][x].set(c != 0);
            }
            if qr[y][x - 1].module_type() == ModuleType::Data {
                let c = structure_bytes_tmp[idx / 8] & (1 << (7 - idx % 8));
                idx += 1;
                qr[y][x - 1].set(c != 0);
            }
        }

        rev = !rev;
    }

    #[cfg(debug_assertions)]
    {
        let version = Version::from_n(qr.size);
        assert_eq!(idx - version.missing_bits(), version.max_bytes() * 8);
    }
}

const MASKS: [Mask; 8] = [
    Mask::Checkerboard,
    Mask::HorizontalLines,
    Mask::VerticalLines,
    Mask::DiagonalLines,
    Mask::LargeCheckerboard,
    Mask::Fields,
    Mask::Diamonds,
    Mask::Meadow,
];

/// Returns the mask with the lowest penalty on the final symbol (the first one on ties)
fn best_mask(qr: &QRCode, quality: ECL) -> Mask {
    let mut best_score = u32::MAX;
    let mut best_mask = MASKS[0];

    // One scratch symbol; each mask only restores the `size * size` modules in use
    let modules = qr.size * qr.size;
    let mut copy = qr.clone();
    let mut scorer = score::Scorer::new();

    for mask in MASKS {
        copy.data[..modules].copy_from_slice(&qr.data[..modules]);

        // The penalty is evaluated on the final symbol, format information included
        default::create_matrix_format_info(&mut copy, quality, mask);
        datamasking::mask(&mut copy, mask);
        // Columns must be scored on the *masked* matrix: with a transpose
        // taken before masking, every vertical penalty was a constant across
        // masks, so the columns never influenced which mask is chosen.
        let matrix_score = scorer.score(&copy);
        if matrix_score < best_score {
            best_score = matrix_score;
            best_mask = mask;
        }
    }

    best_mask
}

/// Places the data on `qr` (a fresh `QRCode::default(version.size())`), picks
/// the mask when none is forced, and applies it
pub fn place_on_matrix(
    qr: &mut QRCode,
    structure_as_binarystring: &CompactQR,
    quality: ECL,
    version: Version,
    mask: &mut Option<Mask>,
) {
    default::draw_function_patterns(qr, version);
    place_on_matrix_data(qr, structure_as_binarystring);

    // A forced mask needs no scoring
    let best_mask = match *mask {
        Some(forced) => forced,
        None => best_mask(qr, quality),
    };
    *mask = Some(best_mask);

    default::create_matrix_format_info(qr, quality, best_mask);
    datamasking::mask(qr, best_mask);

    qr.mask = *mask;
}

/// Encodes `input` into `qr`, which must be a fresh
/// `QRCode::default(version.size())`. The matrix is filled in place: it is
/// ~31 KB, and returning it by value from each layer copied it every time.
pub fn create_matrix(
    qr: &mut QRCode,
    input: &[u8],
    ecl: ECL,
    mode: Mode,
    version: Version,
    mask: &mut Option<Mask>,
) {
    let data_codewords = encode::encode(input, ecl, mode, version);
    let structure = polynomials::structure(data_codewords.get_data(), ecl, version);

    let max = version.max_bytes() * 8;
    let structure_binstring = CompactQR::from_array(&structure, max + version.missing_bits());

    place_on_matrix(qr, &structure_binstring, ecl, version, mask);
    qr.mode = Some(mode);
    qr.ecl = Some(ecl);
    qr.version = Some(version);
}
