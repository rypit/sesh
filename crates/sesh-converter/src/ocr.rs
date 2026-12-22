//! OCR with Tesseract: the orientation check first (a page Tesseract is
//! sure is turned is turned upright), then the text, English only.

use crate::Refused;
use crate::picture;
use crate::tools::{self, Scratch};

/// How sure Tesseract must be of a page's orientation to turn it.
const SURE: f64 = 2.0;

/// The degrees to turn a page clockwise, from Tesseract's orientation
/// check; none when it isn't sure or can't tell.
fn rotation(png: &str, scratch: &Scratch) -> Option<u32> {
    let ran = tools::run(
        "tesseract",
        &[png, "stdout", "--psm", "0", "-l", "osd"],
        &scratch.dir,
        60,
    )
    .ok()?;
    if !ran.ok {
        return None;
    }
    let out = String::from_utf8_lossy(&ran.out);
    let field = |name: &str| {
        out.lines()
            .find_map(|l| l.strip_prefix(name))
            .map(str::trim)
            .map(str::to_string)
    };
    let rotate: u32 = field("Rotate:")?.parse().ok()?;
    let sure: f64 = field("Orientation confidence:")?.parse().ok()?;
    (sure >= SURE && matches!(rotate, 90 | 180 | 270)).then_some(rotate)
}

/// The text of one page or picture, from a greyscale PNG.
pub fn text(png: &[u8], scratch: &Scratch, name: &str) -> Result<String, Refused> {
    let mut path = scratch.put(name, png)?;
    if let Some(deg) = rotation(&path.to_string_lossy(), scratch) {
        let upright = picture::turned(png, deg)?;
        path = scratch.put(&format!("upright-{name}"), &upright)?;
    }
    let p = path.to_string_lossy();
    let ran = tools::run(
        "tesseract",
        &[&p, "stdout", "-l", "eng", "--psm", "3"],
        &scratch.dir,
        90,
    )?;
    if !ran.ok {
        return Err(Refused::Unreadable);
    }
    Ok(String::from_utf8_lossy(&ran.out).trim().to_string())
}
