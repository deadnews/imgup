use std::io::Cursor;

use anyhow::{Context, Result};
use image::codecs::jpeg::JpegEncoder;
use image::imageops::FilterType;
use image::{DynamicImage, ImageFormat, Rgb, RgbImage, Rgba, RgbaImage};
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
    let img = image::load_from_memory_with_format(data, format).context("decode image")?;
    let (orig_w, orig_h) = (img.width(), img.height());

    let resized = img.resize(THUMBNAIL_SIZE, THUMBNAIL_SIZE, FilterType::Lanczos3);

    let (w, h) = (resized.width(), resized.height());
    let mut canvas = RgbaImage::from_pixel(w, h + CAPTION_HEIGHT, Rgba([255; 4]));
    image::imageops::overlay(&mut canvas, &resized.to_rgba8(), 0, 0);
    let mut canvas = DynamicImage::ImageRgba8(canvas).into_rgb8();

    let caption = format!(
        "{orig_w}x{orig_h} ({}) [{}]",
        format_name(format),
        human_size(data.len())
    );
    draw_text(&mut canvas, w / 5, h, &caption);

    let mut buf = Cursor::new(Vec::with_capacity(32 * 1024));
    let encoder = JpegEncoder::new_with_quality(&mut buf, JPEG_QUALITY);
    DynamicImage::ImageRgb8(canvas)
        .write_with_encoder(encoder)
        .context("encode thumbnail")?;

    Ok(buf.into_inner())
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
    clippy::cast_sign_loss,
    clippy::cast_possible_truncation,
    clippy::cast_possible_wrap,
    clippy::cast_precision_loss,
    reason = "glyph coordinates and pixel blending operate within safe bounds after bounds check"
)]
fn draw_text(canvas: &mut RgbImage, x: u32, y: u32, text: &str) {
    let font = FontRef::from_index(FONT_DATA, 0).expect("embedded font is valid");
    let glyph_metrics = font.glyph_metrics(&[]).scale(FONT_SIZE);
    let ascent = font.metrics(&[]).scale(FONT_SIZE).ascent;
    let baseline_y = (y as f32 + ascent).round() as i32;
    let mut pen_x = x as f32;

    let mut context = ScaleContext::new();
    let mut scaler = context.builder(font).size(FONT_SIZE).hint(true).build();
    let render = Render::new(&[Source::Outline]);

    for ch in text.chars() {
        let glyph = font.charmap().map(ch);
        let mask = render
            .render(&mut scaler, glyph)
            .expect("embedded font has outlines");
        let (width, height) = (mask.placement.width, mask.placement.height);
        let gx = pen_x.round() as i32 + mask.placement.left;
        let gy = baseline_y - mask.placement.top;

        for row in 0..height {
            for col in 0..width {
                let alpha = mask.data[(row * width + col) as usize];
                if alpha == 0 {
                    continue;
                }
                let px = gx + col as i32;
                let py = gy + row as i32;
                if px >= 0
                    && py >= 0
                    && (px as u32) < canvas.width()
                    && (py as u32) < canvas.height()
                {
                    let (ux, uy) = (px as u32, py as u32);
                    let bg = canvas.get_pixel(ux, uy).0;
                    let a = f32::from(alpha) / 255.0;
                    let blend = |c: u8| (f32::from(c) * (1.0 - a)) as u8;
                    canvas.put_pixel(ux, uy, Rgb(bg.map(blend)));
                }
            }
        }

        pen_x += glyph_metrics.advance_width(glyph);
    }
}

#[cfg(test)]
pub(crate) fn create_test_png() -> Vec<u8> {
    let img = RgbImage::from_pixel(100, 100, Rgb([0, 0, 0]));
    let mut buf = Cursor::new(Vec::new());
    DynamicImage::ImageRgb8(img)
        .write_to(&mut buf, ImageFormat::Png)
        .expect("encoding test PNG should never fail");
    buf.into_inner()
}

#[cfg(test)]
mod tests {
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
        DynamicImage::ImageRgba8(img)
            .write_to(&mut buf, ImageFormat::Png)
            .unwrap();

        let thumb = make_thumbnail(&buf.into_inner()).unwrap();
        let pixel = image::load_from_memory(&thumb).unwrap().to_rgb8()[(50, 50)];
        assert!(pixel.0.iter().all(|&c| c > 250), "{pixel:?}");
    }

    #[test]
    fn test_draw_text_is_hinted() {
        let mut canvas = RgbImage::from_pixel(20, 20, Rgb([255; 3]));
        draw_text(&mut canvas, 0, 0, "E");

        let top_edge = canvas
            .rows()
            .filter_map(|row| row.map(|p| p.0[0]).min())
            .find(|&darkest| darkest < 255)
            .unwrap();
        assert!(top_edge < 64, "{top_edge}");
    }

    #[test]
    fn test_format_name() {
        assert_eq!(format_name(ImageFormat::Png), "PNG");
        assert_eq!(format_name(ImageFormat::Jpeg), "JPEG");
        assert_eq!(format_name(ImageFormat::Gif), "GIF");
        assert_eq!(format_name(ImageFormat::WebP), "WebP");
    }
}
