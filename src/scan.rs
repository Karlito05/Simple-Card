//! Reads cards from camera frames: finds and decodes the barcode or QR code
//! on the back, and picks the main color from the front.
//!
//! Nothing here touches the camera, so it builds and is tested on desktop too.
#![cfg_attr(not(target_os = "android"), allow(dead_code))]

use std::collections::HashSet;

use rxing::{BarcodeFormat, DecodeHints, helpers::detect_in_luma_slice_with_hints};
use slint::{Color, Rgb8Pixel, SharedPixelBuffer};

use crate::CodeFormat;

/// A YUV 4:2:0 camera frame, copied out of the camera buffer.
pub struct Frame {
    pub width: usize,
    pub height: usize,
    pub y: Vec<u8>,
    pub y_row_stride: usize,
    pub u: Vec<u8>,
    pub v: Vec<u8>,
    pub uv_row_stride: usize,
    pub uv_pixel_stride: usize,
}

/// Clockwise rotation that turns a sensor frame upright.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Rotation {
    None,
    Quarter,
    Half,
    ThreeQuarters,
}

impl Rotation {
    pub fn from_degrees(degrees: i32) -> Self {
        match degrees.rem_euclid(360) {
            90 => Rotation::Quarter,
            180 => Rotation::Half,
            270 => Rotation::ThreeQuarters,
            _ => Rotation::None,
        }
    }

    fn output_size(self, width: usize, height: usize) -> (usize, usize) {
        match self {
            Rotation::Quarter | Rotation::ThreeQuarters => (height, width),
            _ => (width, height),
        }
    }

    /// Maps a pixel of the rotated image back to the source image.
    fn source(self, x: usize, y: usize, width: usize, height: usize) -> (usize, usize) {
        match self {
            Rotation::None => (x, y),
            Rotation::Quarter => (y, height - 1 - x),
            Rotation::Half => (width - 1 - x, height - 1 - y),
            Rotation::ThreeQuarters => (width - 1 - y, x),
        }
    }
}

impl Frame {
    /// The upright grayscale image, used to find codes.
    pub fn upright_luma(&self, rotation: Rotation) -> (Vec<u8>, usize, usize) {
        let (width, height) = rotation.output_size(self.width, self.height);
        let mut luma = Vec::with_capacity(width * height);
        for y in 0..height {
            for x in 0..width {
                let (sx, sy) = rotation.source(x, y, self.width, self.height);
                luma.push(self.y[sy * self.y_row_stride + sx]);
            }
        }
        (luma, width, height)
    }

    /// An upright color image that keeps every `step`-th pixel, for the viewfinder.
    pub fn upright_preview(&self, rotation: Rotation, step: usize) -> SharedPixelBuffer<Rgb8Pixel> {
        let (full_width, full_height) = rotation.output_size(self.width, self.height);
        let (width, height) = (full_width / step, full_height / step);
        let mut buffer = SharedPixelBuffer::<Rgb8Pixel>::new(width as u32, height as u32);
        let pixels = buffer.make_mut_slice();
        for y in 0..height {
            for x in 0..width {
                let (sx, sy) = rotation.source(x * step, y * step, self.width, self.height);
                pixels[y * width + x] = self.rgb(sx, sy);
            }
        }
        buffer
    }

    fn rgb(&self, x: usize, y: usize) -> Rgb8Pixel {
        let luma = self.y[y * self.y_row_stride + x] as f32;
        let chroma = (y / 2) * self.uv_row_stride + (x / 2) * self.uv_pixel_stride;
        let u = *self.u.get(chroma).unwrap_or(&128) as f32 - 128.0;
        let v = *self.v.get(chroma).unwrap_or(&128) as f32 - 128.0;
        let channel = |value: f32| value.clamp(0.0, 255.0) as u8;
        Rgb8Pixel {
            r: channel(luma + 1.402 * v),
            g: channel(luma - 0.344 * u - 0.714 * v),
            b: channel(luma + 1.772 * u),
        }
    }
}

/// Finds a barcode or QR code anywhere in a grayscale image.
pub fn decode(luma: &[u8], width: usize, height: usize) -> Option<(CodeFormat, String)> {
    let mut hints = DecodeHints {
        PossibleFormats: Some(HashSet::from([
            BarcodeFormat::QR_CODE,
            BarcodeFormat::CODE_128,
            BarcodeFormat::EAN_13,
            BarcodeFormat::EAN_8,
            BarcodeFormat::UPC_A,
            BarcodeFormat::CODE_39,
            BarcodeFormat::ITF,
        ])),
        ..DecodeHints::default()
    };
    let result =
        detect_in_luma_slice_with_hints(luma, width as u32, height as u32, None, &mut hints)
            .ok()?;
    let format = match result.getBarcodeFormat() {
        BarcodeFormat::QR_CODE => CodeFormat::Qr,
        BarcodeFormat::EAN_13 => CodeFormat::Ean13,
        BarcodeFormat::EAN_8 => CodeFormat::Ean8,
        BarcodeFormat::UPC_A => CodeFormat::Upca,
        BarcodeFormat::CODE_39 => CodeFormat::Code39,
        BarcodeFormat::ITF => CodeFormat::Itf,
        _ => CodeFormat::Code128,
    };
    let value = result.getText().trim().to_owned();
    (!value.is_empty()).then_some((format, value))
}

/// The main color in the middle of an image, where the guide frame puts the card.
/// Saturated colors win over the white, gray and black of text and glare.
pub fn card_color(image: &SharedPixelBuffer<Rgb8Pixel>) -> Color {
    let (width, height) = (image.width() as usize, image.height() as usize);
    let pixels = image.as_slice();
    // 8 levels per channel: [weight, red sum, green sum, blue sum].
    let mut buckets = vec![[0f32; 4]; 512];

    for y in height / 3..height * 2 / 3 {
        for x in width / 10..width * 9 / 10 {
            let Rgb8Pixel { r, g, b } = pixels[y * width + x];
            let max = r.max(g).max(b) as f32;
            let min = r.min(g).min(b) as f32;
            let saturation = if max > 0.0 { (max - min) / max } else { 0.0 };
            let weight = 1.0 + 4.0 * saturation;
            let bucket =
                &mut buckets[(r as usize >> 5) << 6 | (g as usize >> 5) << 3 | b as usize >> 5];
            bucket[0] += weight;
            bucket[1] += weight * r as f32;
            bucket[2] += weight * g as f32;
            bucket[3] += weight * b as f32;
        }
    }

    let best = buckets
        .iter()
        .max_by(|a, b| a[0].total_cmp(&b[0]))
        .filter(|bucket| bucket[0] > 0.0);
    match best {
        Some([weight, r, g, b]) => {
            Color::from_rgb_u8((r / weight) as u8, (g / weight) as u8, (b / weight) as u8)
        }
        None => Color::from_rgb_u8(0x30, 0x44, 0xD6),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::codes;

    /// Renders a code the way the app shows it, scaled up and padded like a photo.
    fn photo_of(format: CodeFormat, value: &str) -> (Vec<u8>, usize, usize) {
        let image = codes::render(format, value);
        let buffer = image.to_rgb8().unwrap();
        let (code_width, code_height) = (buffer.width() as usize, buffer.height() as usize);
        let scale = 4;
        let bar_height = if code_height == 1 {
            60
        } else {
            code_height * scale
        };
        let (width, height) = (code_width * scale + 80, bar_height + 80);
        let mut luma = vec![255u8; width * height];
        for y in 0..bar_height {
            for x in 0..code_width * scale {
                let source =
                    buffer.as_slice()[(y / scale).min(code_height - 1) * code_width + x / scale];
                luma[(y + 40) * width + x + 40] = source.r;
            }
        }
        (luma, width, height)
    }

    #[test]
    fn decodes_rendered_codes() {
        for (format, value) in [
            (CodeFormat::Qr, "https://example.com/member/42"),
            (CodeFormat::Ean13, "4006381333931"),
            (CodeFormat::Code128, "MEMBER-42"),
            (CodeFormat::Code39, "ABC-123"),
        ] {
            let (luma, width, height) = photo_of(format, value);
            assert_eq!(
                decode(&luma, width, height),
                Some((format, value.to_owned()))
            );
        }
    }

    #[test]
    fn rotates_frames_upright() {
        // 3x2 frame with distinct luma values: 0 1 2 / 3 4 5.
        let frame = Frame {
            width: 3,
            height: 2,
            y: (0..6).collect(),
            y_row_stride: 3,
            u: vec![128; 4],
            v: vec![128; 4],
            uv_row_stride: 2,
            uv_pixel_stride: 1,
        };
        assert_eq!(frame.upright_luma(Rotation::None).0, vec![0, 1, 2, 3, 4, 5]);
        assert_eq!(
            frame.upright_luma(Rotation::Quarter),
            (vec![3, 0, 4, 1, 5, 2], 2, 3)
        );
        assert_eq!(frame.upright_luma(Rotation::Half).0, vec![5, 4, 3, 2, 1, 0]);
        assert_eq!(
            frame.upright_luma(Rotation::ThreeQuarters).0,
            vec![2, 5, 1, 4, 0, 3]
        );
    }

    #[test]
    fn picks_saturated_card_color() {
        let mut buffer = SharedPixelBuffer::<Rgb8Pixel>::new(30, 30);
        for (index, pixel) in buffer.make_mut_slice().iter_mut().enumerate() {
            // Mostly red card with some white text.
            *pixel = if index % 4 == 0 {
                Rgb8Pixel {
                    r: 250,
                    g: 250,
                    b: 250,
                }
            } else {
                Rgb8Pixel {
                    r: 200,
                    g: 20,
                    b: 30,
                }
            };
        }
        assert_eq!(card_color(&buffer), Color::from_rgb_u8(200, 20, 30));
    }
}
