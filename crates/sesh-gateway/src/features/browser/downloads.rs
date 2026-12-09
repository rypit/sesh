//! What the browser keeps of a download (specs/010 research.md R9): an
//! allowed type within the size limit, under a plain name, as a file
//! reference only its agent resolves. Its bytes never reach the model.

/// The most one download may be.
pub const MAX_BYTES: u64 = 25 * 1024 * 1024;
/// The most downloads an agent holds: the oldest goes first.
pub const PER_AGENT: i64 = 20;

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
