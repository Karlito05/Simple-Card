//! Turns a stored card code into a scannable image.
//!
//! Images are rendered at one pixel per module (bar or QR square) and the UI
//! scales them up with nearest-neighbour filtering, which keeps them tiny and
//! the edges sharp at any screen density.

use barcoders::sym::{code39::Code39, code128::Code128, ean8::EAN8, ean13::EAN13, tf::TF};
use qrcode::QrCode;
use slint::{Image, Rgb8Pixel, SharedPixelBuffer};

use crate::CodeFormat;

const BARCODE_QUIET_ZONE: usize = 10;
const QR_QUIET_ZONE: usize = 4;

/// Returns an empty string when `value` can be encoded as `format`,
/// otherwise a short message the user can act on.
pub fn validate(format: CodeFormat, value: &str) -> String {
    match encode(format, value) {
        Ok(_) => String::new(),
        Err(message) => message.to_owned(),
    }
}

/// Renders `value` as `format`. Invalid input yields an empty image.
pub fn render(format: CodeFormat, value: &str) -> Image {
    match encode(format, value) {
        Ok(Encoded::Bars(modules)) => bars_image(&modules),
        Ok(Encoded::Matrix { width, modules }) => matrix_image(width, &modules),
        Err(_) => Image::default(),
    }
}

enum Encoded {
    Bars(Vec<u8>),
    Matrix { width: usize, modules: Vec<bool> },
}

fn encode(format: CodeFormat, value: &str) -> Result<Encoded, &'static str> {
    let value = value.trim();
    if value.is_empty() {
        return Err("Enter the code");
    }

    if format == CodeFormat::Qr {
        let code = QrCode::new(value.as_bytes()).map_err(|_| "Too long for a QR code")?;
        let modules = code
            .to_colors()
            .into_iter()
            .map(|color| color == qrcode::Color::Dark)
            .collect();
        return Ok(Encoded::Matrix {
            width: code.width(),
            modules,
        });
    }

    let bars = match format {
        CodeFormat::Ean13 => {
            let digits = digits(value, &[12, 13], "EAN-13 needs 12 or 13 digits")?;
            EAN13::new(digits).map_err(check_digit_error)?.encode()
        }
        CodeFormat::Upca => {
            // UPC-A is an EAN-13 with a leading zero; the bars are identical.
            let digits = digits(value, &[11, 12], "UPC-A needs 11 or 12 digits")?;
            EAN13::new(format!("0{digits}"))
                .map_err(check_digit_error)?
                .encode()
        }
        CodeFormat::Ean8 => {
            let digits = digits(value, &[7, 8], "EAN-8 needs 7 or 8 digits")?;
            EAN8::new(digits).map_err(check_digit_error)?.encode()
        }
        CodeFormat::Itf => {
            let digits = digits(value, &[], "ITF needs only digits")?;
            if !digits.len().is_multiple_of(2) {
                return Err("ITF needs an even number of digits");
            }
            TF::interleaved(digits)
                .map_err(|_| "ITF needs only digits")?
                .encode()
        }
        CodeFormat::Code39 => Code39::new(value)
            .map_err(|_| "Code 39 allows only A–Z, 0–9, space and - . $ / + %")?
            .encode(),
        _ => {
            if !value.chars().all(|c| (' '..='~').contains(&c)) {
                return Err("Code 128 allows only plain letters, digits and symbols");
            }
            // Character set C packs digit pairs and gives a shorter code.
            let set = if value.len().is_multiple_of(2) && value.bytes().all(|b| b.is_ascii_digit())
            {
                'Ć'
            } else {
                'Ɓ'
            };
            Code128::new(format!("{set}{value}"))
                .map_err(|_| "Code 128 allows only plain letters, digits and symbols")?
                .encode()
        }
    };
    Ok(Encoded::Bars(bars))
}

/// Strips spaces and dashes people type to group digits, then checks the length.
fn digits(value: &str, lengths: &[usize], message: &'static str) -> Result<String, &'static str> {
    let digits: String = value.chars().filter(|c| *c != ' ' && *c != '-').collect();
    let length_ok = lengths.is_empty() || lengths.contains(&digits.len());
    if !length_ok || !digits.bytes().all(|b| b.is_ascii_digit()) {
        return Err(message);
    }
    Ok(digits)
}

fn check_digit_error(error: barcoders::error::Error) -> &'static str {
    match error {
        barcoders::error::Error::Checksum => "The last digit (check digit) doesn't match",
        _ => "This number can't be encoded",
    }
}

fn bars_image(modules: &[u8]) -> Image {
    let width = modules.len() + 2 * BARCODE_QUIET_ZONE;
    let mut buffer = SharedPixelBuffer::<Rgb8Pixel>::new(width as u32, 1);
    let pixels = buffer.make_mut_slice();
    pixels.fill(WHITE);
    for (pixel, &module) in pixels[BARCODE_QUIET_ZONE..].iter_mut().zip(modules) {
        if module == 1 {
            *pixel = BLACK;
        }
    }
    Image::from_rgb8(buffer)
}

fn matrix_image(width: usize, modules: &[bool]) -> Image {
    let size = width + 2 * QR_QUIET_ZONE;
    let mut buffer = SharedPixelBuffer::<Rgb8Pixel>::new(size as u32, size as u32);
    let pixels = buffer.make_mut_slice();
    pixels.fill(WHITE);
    for (index, &dark) in modules.iter().enumerate() {
        if dark {
            let (row, column) = (index / width + QR_QUIET_ZONE, index % width + QR_QUIET_ZONE);
            pixels[row * size + column] = BLACK;
        }
    }
    Image::from_rgb8(buffer)
}

const WHITE: Rgb8Pixel = Rgb8Pixel {
    r: 255,
    g: 255,
    b: 255,
};
const BLACK: Rgb8Pixel = Rgb8Pixel { r: 0, g: 0, b: 0 };

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn accepts_valid_codes() {
        assert_eq!(validate(CodeFormat::Ean13, "4006381333931"), "");
        assert_eq!(validate(CodeFormat::Ean13, "4 006381 33393"), "");
        assert_eq!(validate(CodeFormat::Upca, "036000291452"), "");
        assert_eq!(validate(CodeFormat::Ean8, "96385074"), "");
        assert_eq!(validate(CodeFormat::Itf, "12345678"), "");
        assert_eq!(validate(CodeFormat::Code39, "ABC-123"), "");
        assert_eq!(validate(CodeFormat::Code128, "Member 42"), "");
        assert_eq!(validate(CodeFormat::Code128, "1234567890"), "");
        assert_eq!(validate(CodeFormat::Code128, "7"), "");
        assert_eq!(validate(CodeFormat::Qr, "https://example.com/card/1"), "");
    }

    #[test]
    fn rejects_invalid_codes() {
        assert_ne!(validate(CodeFormat::Ean13, "4006381333932"), "");
        assert_ne!(validate(CodeFormat::Ean13, "123"), "");
        assert_ne!(validate(CodeFormat::Ean8, "abcdefgh"), "");
        assert_ne!(validate(CodeFormat::Itf, "123"), "");
        assert_ne!(validate(CodeFormat::Code39, "lower"), "");
        assert_ne!(validate(CodeFormat::Code128, "café"), "");
        assert_ne!(validate(CodeFormat::Qr, "   "), "");
    }

    #[test]
    fn renders_images() {
        let barcode = render(CodeFormat::Ean13, "4006381333931").size();
        assert_eq!((barcode.width, barcode.height), (95 + 20, 1));
        let qr = render(CodeFormat::Qr, "hello").size();
        assert_eq!((qr.width, qr.height), (21 + 8, 21 + 8));
        assert_eq!(render(CodeFormat::Ean13, "nope").size().width, 0);
    }
}
