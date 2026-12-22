//! A PDF read a batch of pages at a time: each page's own text, and OCR
//! for a page that has too little of it. Poppler reads and draws the
//! pages; nothing in the PDF runs.

use crate::Refused;
use crate::ocr;
use crate::tools::{self, Scratch};

/// A page with fewer letters than this is OCR'd.
const FEW_LETTERS: usize = 16;
/// The resolution a page is drawn at for OCR.
const DPI: &str = "200";

/// One batch of a PDF.
pub struct Batch {
    pub pages: u32,
    pub first: u32,
    pub last: u32,
    pub ocr: u32,
    pub text: String,
}

/// The PDF's page count, from `pdfinfo`.
pub fn pages(path: &str, scratch: &Scratch) -> Result<u32, Refused> {
    let ran = tools::run("pdfinfo", &[path], &scratch.dir, 30)?;
    if !ran.ok {
        return Err(Refused::Unreadable);
    }
    String::from_utf8_lossy(&ran.out)
        .lines()
        .find_map(|l| l.strip_prefix("Pages:"))
        .and_then(|n| n.trim().parse().ok())
        .ok_or(Refused::Unreadable)
}

fn letters(s: &str) -> usize {
    s.chars().filter(|c| c.is_alphabetic()).count()
}

/// Pages `from` to `from + count - 1` (1-based) of the PDF in `bytes`.
pub fn read(bytes: &[u8], from: u32, count: u32, scratch: &Scratch) -> Result<Batch, Refused> {
    let path = scratch.put("in.pdf", bytes)?;
    let p = path.to_string_lossy().to_string();
    let pages = pages(&p, scratch)?;
    let first = from.max(1);
    if first > pages {
        return Ok(Batch {
            pages,
            first,
            last: first - 1,
            ocr: 0,
            text: String::new(),
        });
    }
    let last = (first + count.max(1) - 1).min(pages);
    let mut text = String::new();
    let mut ocr_pages = 0;
    for page in first..=last {
        let n = page.to_string();
        let ran = tools::run(
            "pdftotext",
            &["-f", &n, "-l", &n, "-enc", "UTF-8", "-q", &p, "-"],
            &scratch.dir,
            30,
        )?;
        let mut page_text = if ran.ok {
            String::from_utf8_lossy(&ran.out).trim().to_string()
        } else {
            String::new()
        };
        if letters(&page_text) < FEW_LETTERS
            && let Some(png) = drawn(&p, &n, scratch)?
        {
            let read = ocr::text(&png, scratch, &format!("page-{n}.png"))?;
            if letters(&read) > letters(&page_text) {
                page_text = read;
                ocr_pages += 1;
            }
        }
        if !text.is_empty() {
            text.push_str("\n\n");
        }
        text.push_str(&page_text);
    }
    Ok(Batch {
        pages,
        first,
        last,
        ocr: ocr_pages,
        text,
    })
}

/// Page `n` drawn as a greyscale PNG.
fn drawn(pdf: &str, n: &str, scratch: &Scratch) -> Result<Option<Vec<u8>>, Refused> {
    let prefix = scratch.dir.join(format!("draw-{n}"));
    let pre = prefix.to_string_lossy();
    let ran = tools::run(
        "pdftoppm",
        &[
            "-f",
            n,
            "-l",
            n,
            "-r",
            DPI,
            "-gray",
            "-png",
            "-singlefile",
            pdf,
            &pre,
        ],
        &scratch.dir,
        60,
    )?;
    if !ran.ok {
        return Ok(None);
    }
    Ok(std::fs::read(format!("{pre}.png")).ok())
}
