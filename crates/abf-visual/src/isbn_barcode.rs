//! Vector EAN-13 for print-cover ISBN placement. No fonts or external assets required.

use std::fmt::Write;

const L: [&str; 10] = [
    "0001101", "0011001", "0010011", "0111101", "0100011", "0110001", "0101111", "0111011",
    "0110111", "0001011",
];
const G: [&str; 10] = [
    "0100111", "0110011", "0011011", "0100001", "0011101", "0111001", "0000101", "0010001",
    "0001001", "0010111",
];
const R: [&str; 10] = [
    "1110010", "1100110", "1101100", "1000010", "1011100", "1001110", "1010000", "1000100",
    "1001000", "1110100",
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IsbnBarcodeError {
    InvalidFormat,
    InvalidPrefix,
    InvalidCheckDigit,
}

impl std::fmt::Display for IsbnBarcodeError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Self::InvalidFormat => "ISBN must contain exactly thirteen ASCII digits",
            Self::InvalidPrefix => "ISBN-13 must begin with 978 or 979",
            Self::InvalidCheckDigit => "ISBN-13 check digit does not match",
        })
    }
}

impl std::error::Error for IsbnBarcodeError {}

/// Convert a valid ISBN-13 to 95 EAN-13 binary modules, excluding quiet zones.
pub fn isbn_ean13_modules(isbn: &str) -> Result<[u8; 95], IsbnBarcodeError> {
    let digits = isbn_digits(isbn)?;
    Ok(encode(&digits))
}

fn isbn_digits(isbn: &str) -> Result<[u8; 13], IsbnBarcodeError> {
    let mut digits = [0; 13];
    let mut len = 0;
    for ch in isbn.chars() {
        if ch == '-' || ch.is_ascii_whitespace() {
            continue;
        }
        if !ch.is_ascii_digit() || len >= digits.len() {
            return Err(IsbnBarcodeError::InvalidFormat);
        }
        digits[len] = ch as u8 - b'0';
        len += 1;
    }
    if len != digits.len() {
        return Err(IsbnBarcodeError::InvalidFormat);
    }
    if digits[..2] != [9, 7] || !matches!(digits[2], 8 | 9) || (digits[2] == 9 && digits[3] == 0) {
        return Err(IsbnBarcodeError::InvalidPrefix);
    }
    let sum: u16 = digits[..12]
        .iter()
        .enumerate()
        .map(|(i, d)| u16::from(*d) * (if i % 2 == 0 { 1 } else { 3 }))
        .sum();
    if ((10 - sum % 10) % 10) as u8 != digits[12] {
        return Err(IsbnBarcodeError::InvalidCheckDigit);
    }
    Ok(digits)
}

fn encode(digits: &[u8; 13]) -> [u8; 95] {
    // A leading 9 uses LGGLGL parity. The ISBN-prefix validator proves it is 9.
    let mut bits = String::with_capacity(95);
    bits.push_str("101");
    for (digit, parity) in digits[1..7].iter().zip(b"LGGLGL") {
        bits.push_str(if *parity == b'L' {
            L[*digit as usize]
        } else {
            G[*digit as usize]
        });
    }
    bits.push_str("01010");
    for digit in &digits[7..] {
        bits.push_str(R[*digit as usize]);
    }
    bits.push_str("101");

    let mut modules = [0; 95];
    for (out, bit) in modules.iter_mut().zip(bits.bytes()) {
        *out = bit - b'0';
    }
    modules
}

/// Produce a black-on-white SVG with guard bars and 11/7-module quiet zones.
/// It represents an ISBN only: no optional publisher-specific price supplement.
pub fn render_isbn_barcode(isbn: &str) -> Result<String, IsbnBarcodeError> {
    let digits = isbn_digits(isbn)?;
    let modules = encode(&digits);
    let mut svg = String::from(
        r#"<svg xmlns="http://www.w3.org/2000/svg" width="37.29mm" height="26.4mm" viewBox="0 0 113 80" shape-rendering="crispEdges" role="img" aria-label="ISBN barcode"><rect width="113" height="80" fill="white"/><g fill="black">"#,
    );
    for (i, bit) in modules.into_iter().enumerate() {
        if bit != 0 {
            let tall = matches!(i, 0..=2 | 45..=49 | 92..=94);
            let height = if tall { 74 } else { 69 };
            let x = i + 11;
            write!(svg, r#"<rect x="{x}" y="0" width="1" height="{height}"/>"#)
                .expect("writing to String cannot fail");
        }
    }
    svg.push_str(
        r#"</g><g font-size="7" fill="black" text-anchor="middle" font-family="monospace">"#,
    );
    for (i, d) in digits.into_iter().enumerate() {
        let x = match i {
            0 => 5.0,
            1..=6 => 17.5 + (i - 1) as f64 * 7.0,
            _ => 64.5 + (i - 7) as f64 * 7.0,
        };
        write!(svg, r#"<text x="{x}" y="77">{d}</text>"#).expect("writing to String cannot fail");
    }
    svg.push_str("</g></svg>");
    Ok(svg)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn known_isbn_has_standard_left_parity_and_guards() {
        let bars = isbn_ean13_modules("978-0-306-40615-7").unwrap();
        let encoded: String = bars.into_iter().map(|bit| char::from(b'0' + bit)).collect();
        assert_eq!(
            encoded,
            concat!(
                "101", "0111011", "0001001", "0100111", "0111101", "0100111", "0101111", "01010",
                "1011100", "1110010", "1010000", "1100110", "1001110", "1000100", "101"
            )
        );
    }

    #[test]
    fn rejects_non_isbn_and_bad_check_digits() {
        assert_eq!(
            isbn_ean13_modules("9780306406158"),
            Err(IsbnBarcodeError::InvalidCheckDigit)
        );
        assert_eq!(
            isbn_ean13_modules("4006381333931"),
            Err(IsbnBarcodeError::InvalidPrefix)
        );
        assert_eq!(
            isbn_ean13_modules("97803064061<script>"),
            Err(IsbnBarcodeError::InvalidFormat)
        );
    }

    #[test]
    fn svg_reserves_quiet_zones_and_normalizes_spaces() {
        let svg = render_isbn_barcode(" 978 0 306 40615 7 ").unwrap();
        assert_eq!(svg, render_isbn_barcode("9780306406157").unwrap());
        assert!(svg.contains(r#"viewBox="0 0 113 80""#));
        assert!(svg.contains(r#"<rect x="11" y="0" width="1" height="74"/>"#));
        assert!(svg.contains(r#"<rect x="105" y="0" width="1" height="74"/>"#));
    }
}
