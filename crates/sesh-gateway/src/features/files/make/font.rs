//! The one font a made PDF uses (DejaVu Sans; its licence is beside it
//! in `assets/`): which characters it can set, how wide they are, and a
//! copy cut down to the glyphs a document uses. The font is the
//! gateway's own file, never anything an agent or a person supplied.

use std::collections::{BTreeSet, HashMap};
use std::sync::OnceLock;

pub static DATA: &[u8] = include_bytes!("../../../../assets/DejaVuSans.ttf");

/// The name the font goes by in a PDF.
pub const NAME: &str = "DejaVuSans";

pub struct Font {
    /// The glyph for each character the font has.
    glyphs: HashMap<char, u16>,
    /// Each glyph's advance, in font units; the last stands for the rest.
    advances: Vec<u16>,
    /// Font units to thousandths of the text size.
    scale: f32,
    /// Ascent, descent, capital height and the bounding box, in font units.
    shape: [i16; 7],
}

/// Scripts the font has glyphs for but this writer can't set: they run
/// right to left or need their letters joined and placed.
fn unsupported_script(c: char) -> bool {
    matches!(c as u32, 0x0590..=0x0FFF | 0x1780..=0x18AF | 0xFB1D..=0xFDFF | 0xFE70..=0xFEFF)
}

fn i16_at(d: &[u8], at: usize) -> Option<i16> {
    Some(i16::from_be_bytes([*d.get(at)?, *d.get(at + 1)?]))
}

/// The font's character map: its table for all of Unicode if it has
/// one, else the one for the first 65,536 characters.
fn char_map(cmap: &[u8]) -> Option<HashMap<char, u16>> {
    let n = be16(cmap, 2)?;
    let table = |platform: usize, encoding: usize| {
        (0..n).find_map(|i| {
            let rec = 4 + 8 * i;
            (be16(cmap, rec)? == platform && be16(cmap, rec + 2)? == encoding)
                .then(|| cmap.get(be32(cmap, rec + 4)?..))
                .flatten()
        })
    };
    let mut map = HashMap::new();
    if let Some(t) = table(3, 10).filter(|t| be16(t, 0) == Some(12)) {
        for g in 0..be32(t, 12)? {
            let at = 16 + 12 * g;
            let (first, last, glyph) = (be32(t, at)?, be32(t, at + 4)?, be32(t, at + 8)?);
            for (i, code) in (first..=last.min(0x10_FFFF)).enumerate() {
                if let (Some(c), Ok(g)) = (char::from_u32(code as u32), u16::try_from(glyph + i)) {
                    map.insert(c, g);
                }
            }
        }
        return Some(map);
    }
    let t = table(3, 1).filter(|t| be16(t, 0) == Some(4))?;
    let segs = be16(t, 6)? / 2;
    let (ends, starts) = (14, 16 + 2 * segs);
    let (deltas, offsets) = (starts + 2 * segs, starts + 4 * segs);
    for s in 0..segs {
        let (first, last) = (be16(t, starts + 2 * s)?, be16(t, ends + 2 * s)?);
        let (delta, offset) = (be16(t, deltas + 2 * s)?, be16(t, offsets + 2 * s)?);
        for code in first..=last.min(0xFFFE) {
            let glyph = if offset == 0 {
                (code + delta) & 0xFFFF
            } else {
                match be16(t, offsets + 2 * s + offset + 2 * (code - first))? {
                    0 => 0,
                    g => (g + delta) & 0xFFFF,
                }
            };
            if let Some(c) = char::from_u32(code as u32) {
                map.insert(c, glyph as u16);
            }
        }
    }
    Some(map)
}

fn parse() -> Option<Font> {
    let (head, hhea, hmtx) = (
        table(DATA, b"head")?,
        table(DATA, b"hhea")?,
        table(DATA, b"hmtx")?,
    );
    let advances = (0..be16(hhea, 34)?)
        .map(|g| be16(hmtx, 4 * g).map(|a| a as u16))
        .collect::<Option<Vec<u16>>>()?;
    let (up, down) = (i16_at(hhea, 4)?, i16_at(hhea, 6)?);
    // The capital height, where the font says it.
    let cap = table(DATA, b"OS/2")
        .filter(|t| be16(t, 0).is_some_and(|v| v >= 2))
        .and_then(|t| i16_at(t, 88))
        .unwrap_or(up);
    Some(Font {
        glyphs: char_map(table(DATA, b"cmap")?)?,
        advances,
        scale: 1000.0 / f32::from(be16(head, 18).filter(|u| *u > 0)? as u16),
        shape: [
            up,
            down,
            cap,
            i16_at(head, 36)?,
            i16_at(head, 38)?,
            i16_at(head, 40)?,
            i16_at(head, 42)?,
        ],
    })
}

impl Font {
    /// The font, read once.
    pub fn load() -> Result<&'static Font, String> {
        static FONT: OnceLock<Option<Font>> = OnceLock::new();
        FONT.get_or_init(parse)
            .as_ref()
            .ok_or_else(|| "the PDF font is unreadable".to_string())
    }

    /// The glyph for a character this writer can set, or none.
    pub fn glyph(&self, c: char) -> Option<u16> {
        if unsupported_script(c) {
            return None;
        }
        self.glyphs.get(&c).copied().filter(|g| *g != 0)
    }

    /// A glyph's advance, in thousandths of the text size.
    pub fn advance(&self, glyph: u16) -> f32 {
        let a = self
            .advances
            .get(usize::from(glyph))
            .or(self.advances.last())
            .copied()
            .unwrap_or(0);
        f32::from(a) * self.scale
    }

    /// Ascent, descent, capital height and the bounding box, in
    /// thousandths of the text size.
    pub fn metrics(&self) -> (f32, f32, f32, [f32; 4]) {
        let v = self.shape.map(|v| f32::from(v) * self.scale);
        (v[0], v[1], v[2], [v[3], v[4], v[5], v[6]])
    }
}

fn be16(d: &[u8], at: usize) -> Option<usize> {
    Some(usize::from(u16::from_be_bytes([
        *d.get(at)?,
        *d.get(at + 1)?,
    ])))
}

fn be32(d: &[u8], at: usize) -> Option<usize> {
    let b = d.get(at..at + 4)?;
    Some(u32::from_be_bytes([b[0], b[1], b[2], b[3]]) as usize)
}

fn table<'a>(font: &'a [u8], tag: &[u8; 4]) -> Option<&'a [u8]> {
    let n = be16(font, 4)?;
    (0..n).find_map(|i| {
        let rec = 12 + 16 * i;
        (font.get(rec..rec + 4)? == tag)
            .then(|| font.get(be32(font, rec + 8)?..be32(font, rec + 8)? + be32(font, rec + 12)?))
            .flatten()
    })
}

/// The glyphs a composite glyph is built from.
fn components(glyph: &[u8]) -> Vec<u16> {
    let mut out = vec![];
    if glyph.len() < 10 || i16::from_be_bytes([glyph[0], glyph[1]]) >= 0 {
        return out;
    }
    let mut at = 10;
    while let (Some(flags), Some(g)) = (be16(glyph, at), be16(glyph, at + 2)) {
        out.push(g as u16);
        at += 4 + if flags & 0x1 != 0 { 4 } else { 2 };
        at += match flags {
            f if f & 0x80 != 0 => 8,
            f if f & 0x40 != 0 => 4,
            f if f & 0x8 != 0 => 2,
            _ => 0,
        };
        if flags & 0x20 == 0 {
            break;
        }
    }
    out
}

fn checksum(d: &[u8]) -> u32 {
    d.chunks(4).fold(0u32, |sum, c| {
        let mut w = [0u8; 4];
        w[..c.len()].copy_from_slice(c);
        sum.wrapping_add(u32::from_be_bytes(w))
    })
}

/// The font with only `used` glyphs' outlines (and those they are built
/// from): every glyph keeps its number, the others are empty. Only the
/// tables a PDF reader draws from are kept. None if the font isn't laid
/// out as expected, in which case the caller embeds it whole.
pub fn subset(font: &[u8], used: &BTreeSet<u16>) -> Option<Vec<u8>> {
    let (head, maxp, loca, glyf) = (
        table(font, b"head")?,
        table(font, b"maxp")?,
        table(font, b"loca")?,
        table(font, b"glyf")?,
    );
    let count = be16(maxp, 4)?;
    let long = be16(head, 50)? != 0;
    let place = |g: usize| -> Option<(usize, usize)> {
        let at = |i: usize| {
            if long {
                be32(loca, 4 * i)
            } else {
                Some(be16(loca, 2 * i)? * 2)
            }
        };
        let (a, b) = (at(g)?, at(g + 1)?);
        (a <= b && b <= glyf.len()).then_some((a, b))
    };
    // The glyphs to keep: those used, and all they are built from.
    let mut keep: BTreeSet<u16> = BTreeSet::from([0]);
    let mut todo: Vec<u16> = used.iter().copied().collect();
    while let Some(g) = todo.pop() {
        if usize::from(g) >= count || !keep.insert(g) && g != 0 {
            continue;
        }
        let (a, b) = place(usize::from(g))?;
        todo.extend(
            components(&glyf[a..b])
                .into_iter()
                .filter(|c| !keep.contains(c)),
        );
    }
    let mut new_glyf: Vec<u8> = vec![];
    let mut new_loca: Vec<u8> = Vec::with_capacity(4 * (count + 1));
    for g in 0..count {
        new_loca.extend((new_glyf.len() as u32).to_be_bytes());
        if keep.contains(&(g as u16)) {
            let (a, b) = place(g)?;
            new_glyf.extend(&glyf[a..b]);
            while !new_glyf.len().is_multiple_of(4) {
                new_glyf.push(0);
            }
        }
    }
    new_loca.extend((new_glyf.len() as u32).to_be_bytes());
    let mut new_head = head.to_vec();
    // Long offsets; the checksum adjustment is set at the end.
    new_head.get_mut(50..52)?.copy_from_slice(&[0, 1]);
    new_head.get_mut(8..12)?.copy_from_slice(&[0; 4]);
    let mut tables: Vec<([u8; 4], Vec<u8>)> = vec![
        (*b"glyf", new_glyf),
        (*b"head", new_head),
        (*b"loca", new_loca),
    ];
    for tag in [b"hhea", b"hmtx", b"maxp"] {
        tables.push((*tag, table(font, tag)?.to_vec()));
    }
    // The hinting programs, where the font has them.
    for tag in [b"cvt ", b"fpgm", b"prep"] {
        if let Some(t) = table(font, tag) {
            tables.push((*tag, t.to_vec()));
        }
    }
    tables.sort_by_key(|t| t.0);
    let n = tables.len();
    let log = usize::BITS - 1 - n.leading_zeros();
    let mut out: Vec<u8> = vec![0, 1, 0, 0];
    out.extend((n as u16).to_be_bytes());
    out.extend(((16usize << log) as u16).to_be_bytes());
    out.extend((log as u16).to_be_bytes());
    out.extend(((16 * n - (16usize << log)) as u16).to_be_bytes());
    let mut at = 12 + 16 * n;
    let mut head_at = 0;
    for (tag, data) in &tables {
        out.extend(tag);
        out.extend(checksum(data).to_be_bytes());
        out.extend((at as u32).to_be_bytes());
        out.extend((data.len() as u32).to_be_bytes());
        if tag == b"head" {
            head_at = at;
        }
        at += data.len().div_ceil(4) * 4;
    }
    for (_, data) in &tables {
        out.extend(data);
        while !out.len().is_multiple_of(4) {
            out.push(0);
        }
    }
    let adjust = 0xB1B0_AFBAu32.wrapping_sub(checksum(&out));
    out.get_mut(head_at + 8..head_at + 12)?
        .copy_from_slice(&adjust.to_be_bytes());
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_font_sets_latin_greek_and_cyrillic_and_refuses_the_rest() {
        let f = Font::load().unwrap();
        for c in "Aé ñßøŁ€—•… Ωλ Жя 0123 ".chars() {
            assert!(f.glyph(c).is_some(), "{c:?}");
        }
        // No glyph, or a script that needs more than glyphs in a row.
        for c in "中あ한🙂\u{5d0}\u{627}\u{915}\u{e01}".chars() {
            assert!(f.glyph(c).is_none(), "{c:?}");
        }
        assert!(f.advance(f.glyph('W').unwrap()) > f.advance(f.glyph('i').unwrap()));
        let (up, down, cap, bbox) = f.metrics();
        assert!(up > 700.0 && down < -150.0 && cap > 600.0 && bbox[2] > bbox[0]);
    }

    #[test]
    fn a_cut_down_font_keeps_its_glyph_numbers_and_only_the_outlines_used() {
        let f = Font::load().unwrap();
        // "é" is built from "e" and an accent in this font.
        let used: BTreeSet<u16> = "Añé".chars().map(|c| f.glyph(c).unwrap()).collect();
        let small = subset(DATA, &used).expect("the font is laid out as expected");
        assert!(
            small.len() < DATA.len() / 8,
            "{} of {}",
            small.len(),
            DATA.len()
        );
        // Still a font with every glyph number; a used glyph's outline is
        // the original's, byte for byte, and an unused one has none.
        let count = |font: &[u8]| be16(table(font, b"maxp").unwrap(), 4).unwrap();
        assert_eq!(count(&small), count(DATA));
        let outline = |font: &[u8], g: u16| -> Vec<u8> {
            let (head, loca, glyf) = (
                table(font, b"head").unwrap(),
                table(font, b"loca").unwrap(),
                table(font, b"glyf").unwrap(),
            );
            let long = be16(head, 50).unwrap() != 0;
            let at = |i: usize| {
                if long {
                    be32(loca, 4 * i).unwrap()
                } else {
                    be16(loca, 2 * i).unwrap() * 2
                }
            };
            glyf[at(usize::from(g))..at(usize::from(g) + 1)].to_vec()
        };
        let trimmed = |mut v: Vec<u8>| {
            while v.last() == Some(&0) {
                v.pop();
            }
            v
        };
        for g in &used {
            let whole = outline(DATA, *g);
            assert!(!whole.is_empty(), "glyph {g}");
            assert_eq!(trimmed(outline(&small, *g)), trimmed(whole), "glyph {g}");
        }
        // The parts "é" is built from came along.
        let e = f.glyph('e').unwrap();
        assert!(!outline(&small, e).is_empty());
        let z = f.glyph('Z').unwrap();
        assert!(!outline(DATA, z).is_empty() && outline(&small, z).is_empty());
        for kept in [b"hmtx", b"hhea", b"maxp"] {
            assert_eq!(table(&small, kept), table(DATA, kept));
        }
        assert!(table(&small, b"cmap").is_none() && table(&small, b"GSUB").is_none());
        // The file's checksum comes out as the format asks.
        assert_eq!(checksum(&small), 0xB1B0_AFBA);
        // Not a font: nothing, and no panic.
        assert!(subset(b"not a font", &used).is_none());
        assert!(subset(&DATA[..2000], &used).is_none());
    }
}
