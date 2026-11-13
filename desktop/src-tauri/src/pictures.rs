//! A user's picture, made from the image they pick (a PNG, JPEG, GIF or WebP of any size): its
//! centre cropped to a square, shrunk to at most [`SIDE`] px, and kept as a JPEG, small enough
//! for the API's 2 MB (a 512 px photo is about 60 KB), before it goes up (state.rs,
//! `set_picture_file`). Its disc shows it round, so the square's corners never show.
//!
//! ```text
//! 4032 × 3024 photo → crop 3024 × 3024 from x = 504 → 512 × 512 JPEG
//! 300 × 200 logo     → crop 200 × 200 from x = 50   → 200 × 200 JPEG (never enlarged)
//! ```

use std::io::Cursor;

use image::codecs::jpeg::JpegEncoder;
use image::imageops::FilterType;
use image::{DynamicImage, Rgb, RgbImage};

use crate::state::Error;

/// The largest side a picture is kept at, in pixels: twice the largest disc (48 px), with room
/// for a profile page's.
pub const SIDE: u32 = 512;

/// The most bytes an image picked may have, before it is made a picture: 25 MB, a phone's
/// largest photo; checked before it is read.
pub const MAX_PICKED: u64 = 25 * 1024 * 1024;

/// JPEG's quality, 0 to 100: 85 keeps a face sharp at a tenth of the size of 100.
const QUALITY: u8 = 85;

/// The picture `bytes` make: their image's centre, square, at most [`SIDE`] px, as a JPEG. An
/// error naming why for what is not an image it reads.
pub fn square(bytes: &[u8]) -> Result<Vec<u8>, Error> {
    let image = image::load_from_memory(bytes)
        .map_err(|_| Error("That isn't a PNG, JPEG, GIF or WebP image.".to_string()))?;
    let cropped = centre(&image);

    // Shrunk only: 3024 px → 512; 200 px stays 200.
    let side = cropped.width().min(SIDE);
    let shrunk = cropped.resize_exact(side, side, FilterType::Lanczos3);

    let mut jpeg = Vec::new();
    JpegEncoder::new_with_quality(&mut Cursor::new(&mut jpeg), QUALITY)
        .encode_image(&on_white(&shrunk))
        .map_err(|error| Error(format!("The picture couldn't be made: {error}")))?;
    Ok(jpeg)
}

/// The largest square in the middle of `image`: 4032 × 3024 → 3024 × 3024 from (504, 0), as
/// (4032 − 3024) / 2 = 504.
fn centre(image: &DynamicImage) -> DynamicImage {
    let (width, height) = (image.width(), image.height());
    let side = width.min(height);
    image.crop_imm((width - side) / 2, (height - side) / 2, side, side)
}

/// `image` laid on white, as JPEG keeps no transparency: each pixel is its colour where opaque,
/// white where clear, and between by its alpha. Half-clear pure red (255, 0, 0, 128):
/// red 255; green and blue 0 × 128/255 + 255 × 127/255 ≈ 127.
fn on_white(image: &DynamicImage) -> RgbImage {
    let rgba = image.to_rgba8();
    RgbImage::from_fn(rgba.width(), rgba.height(), |x, y| {
        let [red, green, blue, alpha] = rgba.get_pixel(x, y).0;
        let blend = |channel: u8| {
            let (channel, alpha) = (u32::from(channel), u32::from(alpha));
            let mixed = (channel * alpha + 255 * (255 - alpha) + 127) / 255;
            u8::try_from(mixed).unwrap_or(u8::MAX)
        };
        Rgb([blend(red), blend(green), blend(blue)])
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    use image::{ImageFormat, Rgba, RgbaImage};

    /// `image` encoded as a PNG, as a picked file would be.
    fn png(image: RgbaImage) -> Vec<u8> {
        let mut bytes = Vec::new();
        DynamicImage::ImageRgba8(image)
            .write_to(&mut Cursor::new(&mut bytes), ImageFormat::Png)
            .unwrap();
        bytes
    }

    /// The picture made of `image`, read back.
    fn made(image: RgbaImage) -> DynamicImage {
        let jpeg = square(&png(image)).unwrap();
        assert_eq!(image::guess_format(&jpeg).unwrap(), ImageFormat::Jpeg);
        image::load_from_memory(&jpeg).unwrap()
    }

    #[test]
    fn crops_a_wide_image_to_its_centre_and_shrinks_it() {
        // Blue at the far left and right, red in the middle 600 px: only red stays.
        let image = RgbaImage::from_fn(1200, 600, |x, _| {
            if (300..900).contains(&x) {
                Rgba([255, 0, 0, 255])
            } else {
                Rgba([0, 0, 255, 255])
            }
        });

        let picture = made(image).to_rgb8();

        assert_eq!(picture.dimensions(), (SIDE, SIDE));
        let [red, _, blue] = picture.get_pixel(2, 256).0;
        assert!(
            red > 200 && blue < 60,
            "the left edge is red: {red}, {blue}"
        );
    }

    #[test]
    fn never_enlarges_a_small_image() {
        let picture = made(RgbaImage::from_pixel(300, 200, Rgba([0, 128, 0, 255])));

        assert_eq!((picture.width(), picture.height()), (200, 200));
    }

    #[test]
    fn lays_what_is_clear_on_white() {
        let picture = made(RgbaImage::from_pixel(64, 64, Rgba([0, 0, 0, 0]))).to_rgb8();

        let [red, green, blue] = picture.get_pixel(32, 32).0;
        assert!(red > 245 && green > 245 && blue > 245, "white, not black");
    }

    #[test]
    fn blends_half_clear_by_its_alpha() {
        let blended = on_white(&DynamicImage::ImageRgba8(RgbaImage::from_pixel(
            1,
            1,
            Rgba([255, 0, 0, 128]),
        )));

        assert_eq!(blended.get_pixel(0, 0).0, [255, 127, 127]);
    }

    #[test]
    fn refuses_what_is_not_an_image() {
        let refused = square(b"%PDF-1.7 and the rest").unwrap_err();

        assert_eq!(refused.0, "That isn't a PNG, JPEG, GIF or WebP image.");
    }
}
