use std::io::Cursor;

use anyhow::{Context, Result};
use image::codecs::jpeg::JpegEncoder;
use image::imageops::{self, FilterType};
use image::metadata::Orientation;
use image::{DynamicImage, ImageDecoder, ImageFormat, ImageReader, Rgba, RgbaImage};
use swash::FontRef;
use swash::scale::{Render, ScaleContext, Source};

use crate::util::human_size;

const THUMBNAIL_SIZE: u32 = 300;
const CAPTION_HEIGHT: u32 = 16;
const FONT_SIZE: f32 = 14.0;
const JPEG_QUALITY: u8 = 95;
const FONT_DATA: &[u8] = include_bytes!("fonts/DejaVuSerif.ttf");

/// Detect image format from raw bytes.
pub fn detect_format(data: &[u8]) -> Result<ImageFormat> {
    image::guess_format(data).context("detect image format")
}

/// Generate a JPEG thumbnail with a text caption showing dimensions, format, and file size.
pub fn make_thumbnail(data: &[u8]) -> Result<Vec<u8>> {
    let format = detect_format(data)?;
    let mut decoder = ImageReader::with_format(Cursor::new(data), format)
        .into_decoder()
        .context("decode image")?;
    let orientation = decoder.orientation().unwrap_or(Orientation::NoTransforms);
    let mut img = DynamicImage::from_decoder(decoder).context("decode image")?;
    img.apply_orientation(orientation);
    let (orig_w, orig_h) = (img.width(), img.height());

    let resized = img.resize(THUMBNAIL_SIZE, THUMBNAIL_SIZE, FilterType::Lanczos3);

    let (w, h) = (resized.width(), resized.height());
    let mut canvas = RgbaImage::from_pixel(w, h + CAPTION_HEIGHT, Rgba([255; 4]));
    imageops::overlay(&mut canvas, &resized.to_rgba8(), 0, 0);

    let caption = format!(
        "{orig_w}x{orig_h} ({}) [{}]",
        format_name(format),
        human_size(data.len())
    );
    draw_text(&mut canvas, h, &caption);

    let mut buf = Vec::new();
    DynamicImage::ImageRgba8(canvas)
        .into_rgb8()
        .write_with_encoder(JpegEncoder::new_with_quality(&mut buf, JPEG_QUALITY))
        .context("encode thumbnail")?;

    Ok(buf)
}

fn format_name(fmt: ImageFormat) -> &'static str {
    match fmt {
        ImageFormat::Png => "PNG",
        ImageFormat::Jpeg => "JPEG",
        ImageFormat::Gif => "GIF",
        ImageFormat::WebP => "WebP",
        ImageFormat::Bmp => "BMP",
        ImageFormat::Tiff => "TIFF",
        _ => "Unknown",
    }
}

#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_precision_loss,
    reason = "coordinates are a few hundred pixels at most"
)]
fn draw_text(canvas: &mut RgbaImage, y: u32, text: &str) {
    let font = FontRef::from_index(FONT_DATA, 0).expect("embedded font is valid");
    let charmap = font.charmap();
    let glyph_metrics = font.glyph_metrics(&[]).scale(FONT_SIZE);
    let ascent = font.metrics(&[]).scale(FONT_SIZE).ascent;
    let baseline_y = (y as f32 + ascent).round() as i64;
    let text_width: f32 = text
        .chars()
        .map(|ch| glyph_metrics.advance_width(charmap.map(ch)))
        .sum();
    let mut pen_x = ((canvas.width() as f32 - text_width) / 2.0).max(0.0);

    let mut context = ScaleContext::new();
    let mut scaler = context.builder(font).size(FONT_SIZE).hint(true).build();
    let render = Render::new(&[Source::Outline]);

    for ch in text.chars() {
        let glyph = charmap.map(ch);
        let mask = render
            .render(&mut scaler, glyph)
            .expect("embedded font has outlines");
        let placement = mask.placement;

        let ink = RgbaImage::from_fn(placement.width, placement.height, |col, row| {
            Rgba([0, 0, 0, mask.data[(row * placement.width + col) as usize]])
        });
        let ink_x = pen_x.round() as i64 + i64::from(placement.left);
        let ink_y = baseline_y - i64::from(placement.top);
        imageops::overlay(canvas, &ink, ink_x, ink_y);

        pen_x += glyph_metrics.advance_width(glyph);
    }
}

#[cfg(test)]
pub fn create_test_png() -> Vec<u8> {
    include_bytes!("../tests/fixtures/image.png").to_vec()
}

#[cfg(test)]
mod tests {
    use image::ImageEncoder;

    use super::*;

    #[test]
    fn test_detect_format_png() {
        let data = create_test_png();
        let fmt = detect_format(&data).unwrap();
        assert_eq!(fmt, ImageFormat::Png);
    }

    #[test]
    fn test_detect_format_invalid() {
        let result = detect_format(b"not an image");
        assert!(result.is_err());
    }

    #[test]
    fn test_make_thumbnail() {
        let data = create_test_png();
        let thumb = make_thumbnail(&data).unwrap();
        let fmt = detect_format(&thumb).unwrap();
        assert_eq!(fmt, ImageFormat::Jpeg);
    }

    #[test]
    fn test_make_thumbnail_transparent_on_white() {
        let img = RgbaImage::from_pixel(100, 100, Rgba([0, 0, 0, 0]));
        let mut buf = Cursor::new(Vec::new());
        img.write_to(&mut buf, ImageFormat::Png).unwrap();

        let thumb = make_thumbnail(&buf.into_inner()).unwrap();
        let pixel = image::load_from_memory(&thumb).unwrap().to_rgb8()[(50, 50)];
        assert!(pixel.0.iter().all(|&c| c > 250), "{pixel:?}");
    }

    #[test]
    fn test_make_thumbnail_applies_exif_orientation() {
        let rotate_90 = b"MM\0*\0\0\0\x08\0\x01\x01\x12\0\x03\0\0\0\x01\0\x06\0\0";
        let mut jpeg = Vec::new();
        let mut encoder = JpegEncoder::new(&mut jpeg);
        encoder.set_exif_metadata(rotate_90.to_vec()).unwrap();
        DynamicImage::new_luma8(200, 100)
            .write_with_encoder(encoder)
            .unwrap();

        let thumb = make_thumbnail(&jpeg).unwrap();
        let thumb = image::load_from_memory(&thumb).unwrap();
        assert_eq!((thumb.width(), thumb.height()), (150, 300 + CAPTION_HEIGHT));
    }

    #[test]
    fn test_draw_text_is_hinted() {
        let mut canvas = RgbaImage::from_pixel(20, 20, Rgba([255; 4]));
        draw_text(&mut canvas, 0, "E");

        let top_edge = canvas
            .rows()
            .filter_map(|row| row.map(|p| p.0[0]).min())
            .find(|&darkest| darkest < 255)
            .unwrap();
        assert!(top_edge < 64, "{top_edge}");
    }

    #[test]
    fn test_draw_text_is_centered() {
        let mut canvas = RgbaImage::from_pixel(225, CAPTION_HEIGHT, Rgba([255; 4]));
        draw_text(&mut canvas, 0, "3024x4032 (JPEG) [3.1 MiB]");

        let inked = |x: &u32| (0..CAPTION_HEIGHT).any(|y| canvas[(*x, y)].0[0] < 255);
        let left = (0..225).find(inked).unwrap();
        let right = 224 - (0..225).rfind(inked).unwrap();
        assert!(left.abs_diff(right) <= 2, "{left} {right}");
    }

    #[test]
    fn test_format_name() {
        assert_eq!(format_name(ImageFormat::Png), "PNG");
        assert_eq!(format_name(ImageFormat::Jpeg), "JPEG");
        assert_eq!(format_name(ImageFormat::Gif), "GIF");
        assert_eq!(format_name(ImageFormat::WebP), "WebP");
    }
}
