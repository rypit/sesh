//! What the browser keeps of a download (specs/010 research.md R9): an
//! allowed type within the size limit, under a plain name, as a file
//! reference only its agent resolves. Its bytes never reach the model.

/// The most one download may be.
pub const MAX_BYTES: u64 = 25 * 1024 * 1024;
/// The most downloads an agent holds: the oldest goes first.
pub const PER_AGENT: i64 = 20;
/// The most downloads a page's captures hold in the gateway's memory
/// until the agent's next reply takes them, and their most bytes in
/// all: past either, a capture is refused (issue #189, CWE-770).
pub const HELD: usize = 20;
pub const HELD_BYTES: u64 = 4 * MAX_BYTES;
/// The most refusals waiting for the agent's next reply; later ones
/// are dropped.
pub const REFUSALS_HELD: usize = 50;

/// Why a download was refused, after its name.
pub const TOO_LARGE: &str = "that download is too large (limit 25 MB)";
pub const TOO_MANY: &str =
    "too many downloads at once (limit 20, 100 MB in all, until the next reply)";

/// The types kept, and their usual extensions.
const TYPES: &[(&str, &str)] = &[
    ("application/pdf", "pdf"),
    ("image/png", "png"),
    ("image/jpeg", "jpg"),
    ("text/plain", "txt"),
    ("text/csv", "csv"),
    ("application/msword", "doc"),
    ("application/vnd.ms-excel", "xls"),
    (
        "application/vnd.openxmlformats-officedocument.wordprocessingml.document",
        "docx",
    ),
    (
        "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet",
        "xlsx",
    ),
    (
        "application/vnd.openxmlformats-officedocument.presentationml.presentation",
        "pptx",
    ),
];

/// A download the browser's page handed over, not yet kept.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Captured {
    pub name: String,
    pub mime: String,
    pub bytes: Vec<u8>,
}

/// Downloads captured, and refusals, waiting for the agent's next reply:
/// never more than [`HELD`] downloads, [`HELD_BYTES`] in all, or
/// [`REFUSALS_HELD`] refusals.
#[derive(Default)]
pub struct Waiting {
    fresh: Vec<Captured>,
    refused: Vec<String>,
}

impl Waiting {
    /// The most bytes one more capture may have, if one more is held:
    /// read no more of a body than this.
    pub fn room(&self) -> Option<u64> {
        let held: u64 = self.fresh.iter().map(|c| c.bytes.len() as u64).sum();
        let left = HELD_BYTES.saturating_sub(held);
        (self.fresh.len() < HELD && left > 0).then(|| left.min(MAX_BYTES))
    }

    /// Holds a capture, or gives it back when it doesn't fit: checked
    /// again here, since another capture may have come in while its body
    /// was read.
    pub fn hold(&mut self, c: Captured) -> Result<(), Captured> {
        match self.room() {
            Some(room) if c.bytes.len() as u64 <= room => {
                self.fresh.push(c);
                Ok(())
            }
            _ => Err(c),
        }
    }

    /// A refusal for the agent's next reply, unless enough are waiting.
    pub fn refuse(&mut self, why: String) {
        if self.refused.len() < REFUSALS_HELD {
            self.refused.push(why);
        }
    }

    /// The downloads and refusals waiting, taken.
    pub fn take(&mut self) -> (Vec<Captured>, Vec<String>) {
        (
            std::mem::take(&mut self.fresh),
            std::mem::take(&mut self.refused),
        )
    }
}

/// Whether a document response is a download: said so, or not a page.
pub fn is_download(disposition: &str, content_type: &str) -> bool {
    disposition.to_ascii_lowercase().starts_with("attachment")
        || (!content_type.starts_with("text/html")
            && !content_type.starts_with("application/xhtml")
            && !content_type.is_empty()
            && !content_type.starts_with("text/plain")
            && !content_type.starts_with("image/svg"))
}

/// The type a download is kept as, if allowed: the declared type, or the
/// name's extension when the server says only "octet-stream".
pub fn kind(content_type: &str, filename: &str) -> Option<&'static str> {
    let ct = content_type
        .split(';')
        .next()
        .unwrap_or("")
        .trim()
        .to_ascii_lowercase();
    if let Some((t, _)) = TYPES.iter().find(|(t, _)| *t == ct) {
        return Some(t);
    }
    if ct.is_empty() || ct == "application/octet-stream" || ct == "binary/octet-stream" {
        let ext = filename
            .rsplit('.')
            .next()
            .unwrap_or("")
            .to_ascii_lowercase();
        let ext = if ext == "jpeg" {
            "jpg".to_string()
        } else {
            ext
        };
        return TYPES.iter().find(|(_, e)| *e == ext).map(|(t, _)| *t);
    }
    None
}

/// The file name from a `Content-Disposition` header, or the address's
/// last path segment: never a path, a control character or a leading dot.
pub fn name(disposition: &str, url: &str) -> String {
    let from_header = disposition.split(';').map(str::trim).find_map(|p| {
        let (k, v) = p.split_once('=')?;
        let k = k.trim().to_ascii_lowercase();
        if k == "filename*" {
            let v = v.rsplit("''").next()?;
            Some(
                url::form_urlencoded::parse(format!("x={v}").as_bytes())
                    .next()?
                    .1
                    .to_string(),
            )
        } else if k == "filename" {
            Some(v.trim_matches('"').to_string())
        } else {
            None
        }
    });
    let name = from_header.unwrap_or_else(|| {
        url::Url::parse(url)
            .ok()
            .and_then(|u| u.path_segments()?.next_back().map(str::to_string))
            .unwrap_or_default()
    });
    let name: String = name
        .rsplit(['/', '\\'])
        .next()
        .unwrap_or("")
        .chars()
        .filter(|c| !c.is_control())
        .take(120)
        .collect();
    let name = name.trim().trim_start_matches('.').trim().to_string();
    if name.is_empty() {
        "download".into()
    } else {
        name
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn download_types_are_limited_and_inferred_only_from_octet_streams() {
        // L-FIL-024
        assert_eq!(kind("application/pdf", "x"), Some("application/pdf"));
        assert_eq!(
            kind("application/octet-stream", "bill.PDF"),
            Some("application/pdf")
        );
        assert_eq!(kind("", "photo.jpeg"), Some("image/jpeg"));
        assert_eq!(kind("application/x-msdownload", "setup.exe"), None);
        assert_eq!(kind("application/octet-stream", "setup.exe"), None);
        assert_eq!(
            kind("text/html", "bill.pdf"),
            None,
            "the declared type wins"
        );
        assert_eq!(kind("application/zip", "a.zip"), None);
        assert!(is_download("attachment; filename=x", "text/html"));
        assert!(is_download("", "application/pdf"));
        assert!(!is_download("", "text/html; charset=utf-8"));
        assert!(!is_download("inline", "text/plain"));
    }

    fn one(name: &str, size: usize) -> Captured {
        Captured {
            name: name.into(),
            mime: "application/pdf".into(),
            bytes: vec![0; size],
        }
    }

    #[test]
    fn a_page_cannot_make_the_gateway_hold_more_than_the_waiting_limits() {
        // Issue #189 (CWE-770): captures wait for the agent's next reply;
        // past HELD of them, or HELD_BYTES in all, more are refused and
        // not held, so a page can't grow the gateway's memory.
        let mut w = Waiting::default();
        assert_eq!(w.room(), Some(MAX_BYTES), "an empty wait has a file's room");
        for i in 0..HELD {
            assert!(w.hold(one(&format!("{i}.pdf"), 1)).is_ok());
        }
        assert_eq!(w.room(), None, "no room past HELD files");
        let back = w.hold(one("extra.pdf", 1)).unwrap_err();
        assert_eq!(back.name, "extra.pdf");
        let (fresh, _) = w.take();
        assert_eq!(fresh.len(), HELD);
        assert_eq!(w.room(), Some(MAX_BYTES), "taking them makes room again");

        // By size: four files of 25 MB fill the 100 MB.
        let big = MAX_BYTES as usize;
        for i in 0..(HELD_BYTES / MAX_BYTES) {
            assert!(w.hold(one(&format!("{i}.pdf"), big)).is_ok());
        }
        assert_eq!(w.room(), None, "no room once HELD_BYTES are held");
        assert!(w.hold(one("one-more-byte.pdf", 1)).is_err());
        let (fresh, _) = w.take();
        let held: u64 = fresh.iter().map(|c| c.bytes.len() as u64).sum();
        assert_eq!(held, HELD_BYTES);

        // The room left is what may still be read: less than a file's
        // limit when the held ones leave less.
        assert!(w.hold(one("a.pdf", big)).is_ok());
        assert!(w.hold(one("b.pdf", big)).is_ok());
        assert!(w.hold(one("c.pdf", big)).is_ok());
        assert!(w.hold(one("d.pdf", big - 10)).is_ok());
        assert_eq!(w.room(), Some(10));
        assert!(
            w.hold(one("e.pdf", 11)).is_err(),
            "checked again on holding"
        );
        assert!(w.hold(one("e.pdf", 10)).is_ok());
    }

    #[test]
    fn the_refusals_name_the_limits() {
        assert_eq!(MAX_BYTES, 25 * 1024 * 1024);
        assert!(TOO_LARGE.contains("25 MB"));
        assert_eq!((HELD, HELD_BYTES), (20, 100 * 1024 * 1024));
        assert!(TOO_MANY.contains("20, 100 MB"));
    }

    #[test]
    fn refusals_waiting_are_limited_too() {
        let mut w = Waiting::default();
        for i in 0..(REFUSALS_HELD * 3) {
            w.refuse(format!("{i}.exe: that kind of file isn't allowed"));
        }
        let (_, refused) = w.take();
        assert_eq!(refused.len(), REFUSALS_HELD);
        assert_eq!(refused[0], "0.exe: that kind of file isn't allowed");
    }

    #[test]
    fn download_names_never_carry_a_path() {
        // L-FIL-024
        assert_eq!(name("attachment; filename=\"bill.pdf\"", ""), "bill.pdf");
        assert_eq!(
            name("attachment; filename*=UTF-8''r%C3%A9sum%C3%A9.pdf", ""),
            "résumé.pdf"
        );
        assert_eq!(
            name("attachment; filename=\"../../etc/passwd\"", ""),
            "passwd"
        );
        assert_eq!(name("attachment; filename=\"a\\\\b.pdf\"", ""), "b.pdf");
        assert_eq!(name("attachment", "https://x.test/a/b/c.pdf?x=1"), "c.pdf");
        assert_eq!(name("attachment; filename=\".hidden\"", ""), "hidden");
        assert_eq!(name("attachment; filename=\"a\u{7}b\"", ""), "ab");
        assert_eq!(name("", "https://x.test/"), "download");
    }
}
