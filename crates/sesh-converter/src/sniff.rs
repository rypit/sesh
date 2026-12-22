//! What a file's bytes are, from their own first bytes, beside the type
//! it arrived with. A file whose bytes are not the family its type says
//! is refused before anything decodes it (specs/106 FR-006).

use crate::Refused;

/// The family a file's bytes belong to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Is {
    Pdf,
    Picture(Picture),
    /// A ZIP of an office document's parts.
    Office,
    Rtf,
    /// Plain text: TXT, Markdown, CSV and the like.
    Text,
}

/// The kinds of picture read.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Picture {
    Png,
    Jpeg,
    Gif,
    Webp,
    Tiff,
    Heic,
}

impl Is {
    pub fn name(self) -> &'static str {
        match self {
            Is::Pdf => "pdf",
            Is::Picture(_) => "picture",
            Is::Office => "office",
            Is::Rtf | Is::Text => "text",
        }
    }
}

/// The family a declared type names, if one this reader knows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Says {
    Pdf,
    Picture,
    Office,
    Rtf,
    Text,
    Archive,
    Unknown,
}

const OFFICE: [&str; 9] = [
    "application/vnd.openxmlformats-officedocument.wordprocessingml.document",
    "application/vnd.ms-word.document.macroenabled.12",
    "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet",
    "application/vnd.ms-excel.sheet.macroenabled.12",
    "application/vnd.openxmlformats-officedocument.presentationml.presentation",
    "application/vnd.ms-powerpoint.presentation.macroenabled.12",
    "application/vnd.oasis.opendocument.text",
    "application/vnd.oasis.opendocument.spreadsheet",
    "application/vnd.oasis.opendocument.presentation",
];

fn says(kind: &str) -> Says {
    let k = kind
        .split(';')
        .next()
        .unwrap_or("")
        .trim()
        .to_ascii_lowercase();
    match k.as_str() {
        "application/pdf" => Says::Pdf,
        "application/rtf" | "text/rtf" => Says::Rtf,
        "application/zip" | "application/x-zip-compressed" => Says::Archive,
        k if k.starts_with("image/") => Says::Picture,
        k if OFFICE.contains(&k) => Says::Office,
        k if k.starts_with("text/") => Says::Text,
        "application/json" | "application/xml" => Says::Text,
        _ => Says::Unknown,
    }
}

fn picture(b: &[u8]) -> Option<Picture> {
    if b.starts_with(b"\x89PNG\r\n\x1a\n") {
        return Some(Picture::Png);
    }
    if b.starts_with(&[0xff, 0xd8, 0xff]) {
        return Some(Picture::Jpeg);
    }
    if b.starts_with(b"GIF87a") || b.starts_with(b"GIF89a") {
        return Some(Picture::Gif);
    }
    if b.len() >= 12 && &b[..4] == b"RIFF" && &b[8..12] == b"WEBP" {
        return Some(Picture::Webp);
    }
    if b.starts_with(b"II*\0") || b.starts_with(b"MM\0*") {
        return Some(Picture::Tiff);
    }
    if b.len() >= 12 && &b[4..8] == b"ftyp" {
        let brand = &b[8..12];
        if [
            b"heic", b"heix", b"hevc", b"hevx", b"heim", b"heis", b"mif1", b"msf1",
        ]
        .iter()
        .any(|x| brand == *x)
        {
            return Some(Picture::Heic);
        }
    }
    None
}

/// Whether the text is text: valid UTF-8 with no NUL.
fn is_text(b: &[u8]) -> bool {
    std::str::from_utf8(b).is_ok_and(|s| !s.contains('\0'))
}

/// What `bytes`, sent as `kind`, are, or why they aren't read.
pub fn sniff(bytes: &[u8], kind: &str) -> Result<Is, Refused> {
    if bytes.is_empty() || bytes.iter().all(u8::is_ascii_whitespace) {
        return Err(Refused::Empty);
    }
    let found = if bytes.starts_with(b"%PDF-") {
        Some(Is::Pdf)
    } else if let Some(p) = picture(bytes) {
        Some(Is::Picture(p))
    } else if bytes.starts_with(b"{\\rtf") {
        Some(Is::Rtf)
    } else {
        None
    };
    let zip = bytes.starts_with(b"PK\x03\x04");
    match (says(kind), found) {
        (Says::Pdf, Some(Is::Pdf)) => Ok(Is::Pdf),
        (Says::Pdf, _) => Err(Refused::NotItsKind),
        (Says::Picture, Some(p @ Is::Picture(_))) => Ok(p),
        (Says::Picture, _) => Err(Refused::NotItsKind),
        (Says::Office, _) if zip => Ok(Is::Office),
        (Says::Office, _) => Err(Refused::NotItsKind),
        (Says::Rtf, Some(Is::Rtf)) => Ok(Is::Rtf),
        (Says::Rtf, _) => Err(Refused::NotItsKind),
        (Says::Archive, _) if zip => Err(Refused::Archive),
        (Says::Archive, _) => Err(Refused::NotItsKind),
        (Says::Text, Some(other)) => Ok(other),
        (Says::Text, None) if is_text(bytes) => Ok(Is::Text),
        (Says::Text, None) => Err(Refused::NotItsKind),
        (Says::Unknown, Some(other)) => Ok(other),
        (Says::Unknown, None) if zip => Err(Refused::Archive),
        (Says::Unknown, None) => Err(Refused::UnknownKind),
    }
}
