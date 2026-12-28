use formremote_proto::{limits, CursorShape, Error, ImageFormat, Result, Tile};
use image::codecs::jpeg::JpegEncoder;
use image::ExtendedColorType;

use crate::{Picture, Rect};

const FEW_COLOURS: usize = 96;

/// Compresses one rectangle: without loss when it has few colours, as text and
/// windows have, and as JPEG of the given quality when it is like a photo.
pub fn compress(picture: &Picture, rect: Rect, seq: u32, quality: u8) -> Result<Tile> {
    let mut rgb = Vec::with_capacity(rect.width as usize * rect.height as usize * 3);
    for y in 0..rect.height {
        for pixel in picture.row(rect, y).chunks_exact(Picture::BYTES) {
            rgb.extend([pixel[2], pixel[1], pixel[0]]);
        }
    }
    let mut data = Vec::new();
    let mut format = ImageFormat::Jpeg;
    if few_colours(&rgb) {
        data = png_of(rect.width, rect.height, png::ColorType::Rgb, &rgb)?;
        format = ImageFormat::Png;
    }
    if data.is_empty() || data.len() > limits::TILE_BODY {
        data.clear();
        format = ImageFormat::Jpeg;
        JpegEncoder::new_with_quality(&mut data, quality)
            .encode(&rgb, rect.width, rect.height, ExtendedColorType::Rgb8)
            .map_err(Error::system)?;
    }
    Ok(Tile {
        seq,
        x: rect.x as u16,
        y: rect.y as u16,
        width: rect.width as u16,
        height: rect.height as u16,
        format,
        data,
    })
}

fn few_colours(rgb: &[u8]) -> bool {
    let mut seen = [0u32; 256];
    let mut count = 0;
    let mut before = u32::MAX;
    for pixel in rgb.chunks_exact(3).step_by(3) {
        let colour = u32::from_be_bytes([1, pixel[0], pixel[1], pixel[2]]);
        if colour == before {
            continue;
        }
        before = colour;
        let mut at = (colour.wrapping_mul(0x9e37_79b1) >> 24) as usize;
        while seen[at] != 0 && seen[at] != colour {
            at = (at + 1) % seen.len();
        }
        if seen[at] == 0 {
            seen[at] = colour;
            count += 1;
            if count > FEW_COLOURS {
                return false;
            }
        }
    }
    true
}

fn png_of(width: u32, height: u32, colour: png::ColorType, bytes: &[u8]) -> Result<Vec<u8>> {
    let mut out = Vec::new();
    let mut encoder = png::Encoder::new(&mut out, width, height);
    encoder.set_color(colour);
    encoder.set_depth(png::BitDepth::Eight);
    encoder.set_compression(png::Compression::Fast);
    let mut writer = encoder.write_header().map_err(Error::system)?;
    writer.write_image_data(bytes).map_err(Error::system)?;
    writer.finish().map_err(Error::system)?;
    Ok(out)
}

/// A pointer shape from pixels of alpha, red, green and blue with the colours
/// already multiplied by the alpha.
pub fn compress_cursor(width: u16, height: u16, hot: (u16, u16), argb: &[u32]) -> Result<CursorShape> {
    let mut rgba = Vec::with_capacity(argb.len() * 4);
    for pixel in argb {
        let [alpha, colours @ ..] = pixel.to_be_bytes();
        for colour in colours {
            rgba.push(match alpha {
                0 => 0,
                _ => (u32::from(colour) * 255 / u32::from(alpha)).min(255) as u8,
            });
        }
        rgba.push(alpha);
    }
    Ok(CursorShape {
        width,
        height,
        hot_x: hot.0.min(width.saturating_sub(1)),
        hot_y: hot.1.min(height.saturating_sub(1)),
        png: png_of(width.into(), height.into(), png::ColorType::Rgba, &rgba)?,
    })
}

/// The size a picture says it has, read from its head without decoding it. A
/// viewer compares it with the tile before it hands the picture to a window.
pub fn picture_size(format: ImageFormat, data: &[u8]) -> Option<(u32, u32)> {
    match format {
        ImageFormat::Png => {
            let head = data.get(..24)?;
            if &head[..8] != b"\x89PNG\r\n\x1a\n" || &head[12..16] != b"IHDR" {
                return None;
            }
            let number = |at: usize| u32::from_be_bytes([head[at], head[at + 1], head[at + 2], head[at + 3]]);
            Some((number(16), number(20)))
        }
        ImageFormat::Jpeg => {
            if data.get(..2)? != [0xff, 0xd8] {
                return None;
            }
            let mut at = 2;
            loop {
                let marker = data.get(at..at + 4)?;
                if marker[0] != 0xff {
                    return None;
                }
                let length = usize::from(u16::from_be_bytes([marker[2], marker[3]]));
                if matches!(marker[1], 0xc0..=0xc2) {
                    let size = data.get(at + 5..at + 9)?;
                    let number = |at: usize| u32::from(u16::from_be_bytes([size[at], size[at + 1]]));
                    return Some((number(2), number(0)));
                }
                if length < 2 || !matches!(marker[1], 0xc4 | 0xdb | 0xdd | 0xe0..=0xef | 0xfe) {
                    return None;
                }
                at += 2 + length;
            }
        }
    }
}
