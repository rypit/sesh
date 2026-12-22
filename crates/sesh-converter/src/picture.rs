//! A picture made ready to read: its size checked before its pixels are
//! decoded, its first frame turned upright, and a JPEG at most
//! [`SIDE`] pixels on a side for the model that reads images, with a
//! greyscale PNG beside it for OCR. A HEIC photo is decoded by libheif
//! first.

use crate::Refused;
use crate::sniff::Picture;
use crate::tools::{self, Scratch};
use image::{DynamicImage, ImageDecoder, ImageReader, Limits};
use std::io::Cursor;

/// The most pixels a picture may have (specs/106 Clarifications).
pub const MAX_PIXELS: u64 = 50_000_000;
/// The longest side of the JPEG handed to the model.
pub const SIDE: u32 = 2048;

/// A decoded picture, upright.
pub struct Ready {
    /// The JPEG for the model.
    pub jpeg: Vec<u8>,
    /// A greyscale PNG for OCR, at the picture's own size (cut to
    /// [`SIDE`] times two).
    pub png: Vec<u8>,
    pub width: u32,
    pub height: u32,
}

fn limits() -> Limits {
    let mut l = Limits::default();
    l.max_image_width = Some(65_535);
    l.max_image_height = Some(65_535);
    l.max_alloc = Some(MAX_PIXELS * 4 + (64 << 20));
    l
}

/// The bytes of a picture's format `image` reads: a HEIC is first
/// turned into a PNG by libheif, in the request's scratch.
fn decodable(bytes: &[u8], p: Picture, scratch: &Scratch) -> Result<Vec<u8>, Refused> {
    if p != Picture::Heic {
        return Ok(bytes.to_vec());
    }
    let input = scratch.put("in.heic", bytes)?;
    let out = scratch.dir.join("out.png");
    let (i, o) = (input.to_string_lossy(), out.to_string_lossy());
    let ran = match tools::run("heif-dec", &[&i, &o], &scratch.dir, 60) {
        Ok(r) if r.ok => r,
        Ok(_) | Err(Refused::Unreadable) => {
            tools::run("heif-convert", &[&i, &o], &scratch.dir, 60)?
        }
        Err(e) => return Err(e),
    };
    if !ran.ok {
        return Err(Refused::Unreadable);
    }
    std::fs::read(&out).map_err(|_| Refused::Unreadable)
}

/// Decodes `bytes` as a picture of kind `p`.
pub fn ready(bytes: &[u8], p: Picture, scratch: &Scratch) -> Result<Ready, Refused> {
    let bytes = decodable(bytes, p, scratch)?;
    let (w, h) = ImageReader::new(Cursor::new(&bytes))
        .with_guessed_format()
        .map_err(|_| Refused::Unreadable)?
        .into_dimensions()
        .map_err(|_| Refused::Unreadable)?;
    if u64::from(w) * u64::from(h) > MAX_PIXELS {
        return Err(Refused::TooManyPixels);
    }
    let mut reader = ImageReader::new(Cursor::new(&bytes))
        .with_guessed_format()
        .map_err(|_| Refused::Unreadable)?;
    reader.limits(limits());
    let mut decoder = reader.into_decoder().map_err(|_| Refused::Unreadable)?;
    let orientation = decoder.orientation().ok();
    let mut img = DynamicImage::from_decoder(decoder).map_err(|e| match e {
        image::ImageError::Limits(_) => Refused::TooManyPixels,
        _ => Refused::Unreadable,
    })?;
    if let Some(o) = orientation {
        img.apply_orientation(o);
    }
    let (width, height) = (img.width(), img.height());
    let small = if width.max(height) > SIDE {
        img.resize(SIDE, SIDE, image::imageops::FilterType::Triangle)
    } else {
        img.clone()
    };
    let mut jpeg = Vec::new();
    small
        .to_rgb8()
        .write_to(&mut Cursor::new(&mut jpeg), image::ImageFormat::Jpeg)
        .map_err(|_| Refused::Unreadable)?;
    let ocr = if width.max(height) > SIDE * 2 {
        img.resize(SIDE * 2, SIDE * 2, image::imageops::FilterType::Triangle)
    } else {
        img
    };
    let mut png = Vec::new();
    ocr.to_luma8()
        .write_to(&mut Cursor::new(&mut png), image::ImageFormat::Png)
        .map_err(|_| Refused::Unreadable)?;
    Ok(Ready {
        jpeg,
        png,
        width,
        height,
    })
}

/// A greyscale PNG turned clockwise by `degrees` (90, 180 or 270).
pub fn turned(png: &[u8], degrees: u32) -> Result<Vec<u8>, Refused> {
    let mut reader = ImageReader::new(Cursor::new(png))
        .with_guessed_format()
        .map_err(|_| Refused::Unreadable)?;
    reader.limits(limits());
    let img = reader.decode().map_err(|_| Refused::Unreadable)?;
    let img = match degrees {
        90 => img.rotate90(),
        180 => img.rotate180(),
        270 => img.rotate270(),
        _ => img,
    };
    let mut out = Vec::new();
    img.write_to(&mut Cursor::new(&mut out), image::ImageFormat::Png)
        .map_err(|_| Refused::Unreadable)?;
    Ok(out)
}
