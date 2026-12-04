//! Seam: the only module that reads an outside service's reply body
//! (specs/020 research.md R1). Every read is bounded: a reply announcing
//! more than its limit is refused unread, and one that passes the limit
//! while being read is refused there. Nothing is ever cut short, so a
//! partial reply is never parsed. reqwest decompresses nothing here (no
//! gzip feature), so the bytes counted are the bytes received.

/// The words every over-limit refusal carries, so callers can tell it
/// from other failures ([`is_too_large`]).
const TOO_LARGE: &str = " was larger than ";

/// The audit reason for a reply over its limit (spec FR-003).
pub const AUDIT_REASON: &str = "reply too large";

/// The refusal for a reply from `service` over `limit` bytes.
pub fn too_large(service: &str, limit: usize) -> String {
    format!("the reply from {service}{TOO_LARGE}{}", human(limit))
}

/// Whether a connector's error is an over-limit refusal.
pub fn is_too_large(error: &str) -> bool {
    error.starts_with("the reply from ") && error.contains(TOO_LARGE)
}

fn human(bytes: usize) -> String {
    if bytes >= 1 << 20 && bytes.is_multiple_of(1 << 20) {
        format!("{} MB", bytes >> 20)
    } else if bytes >= 1024 {
        format!("{} KB", bytes.div_ceil(1024))
    } else {
        format!("{bytes} bytes")
    }
}

/// The whole body of `resp`, if it is at most `limit` bytes.
pub async fn read(
    mut resp: reqwest::Response,
    limit: usize,
    service: &str,
) -> Result<Vec<u8>, String> {
    if resp.content_length().is_some_and(|n| n > limit as u64) {
        return Err(too_large(service, limit));
    }
    let mut body = Vec::new();
    loop {
        match resp.chunk().await {
            Ok(Some(c)) => {
                if body.len() + c.len() > limit {
                    return Err(too_large(service, limit));
                }
                body.extend_from_slice(&c);
            }
            Ok(None) => return Ok(body),
            Err(_) => return Err(format!("{service} sent an unreadable reply")),
        }
    }
}

/// The body as text (invalid UTF-8 replaced, as reqwest's `text` does).
pub async fn text(resp: reqwest::Response, limit: usize, service: &str) -> Result<String, String> {
    let b = read(resp, limit, service).await?;
    Ok(String::from_utf8_lossy(&b).into_owned())
}

/// The body parsed as JSON.
pub async fn json(
    resp: reqwest::Response,
    limit: usize,
    service: &str,
) -> Result<serde_json::Value, String> {
    let b = read(resp, limit, service).await?;
    serde_json::from_slice(&b).map_err(|_| format!("{service} sent an unreadable reply"))
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// The non-test part of each gateway source file, by path.
    pub(crate) fn sources() -> Vec<(String, String)> {
        fn walk(dir: &std::path::Path, out: &mut Vec<(String, String)>) {
            for e in std::fs::read_dir(dir).unwrap().flatten() {
                let p = e.path();
                if p.is_dir() {
                    walk(&p, out);
                } else if p.extension().is_some_and(|x| x == "rs") {
                    let text = std::fs::read_to_string(&p).unwrap();
                    let code = text.split("#[cfg(test)]").next().unwrap().to_string();
                    let root = concat!(env!("CARGO_MANIFEST_DIR"), "/src/");
                    let name = p.display().to_string().replace(root, "");
                    out.push((name, code));
                }
            }
        }
        let mut out = vec![];
        walk(
            std::path::Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/src")),
            &mut out,
        );
        out
    }

    /// Where `code` reads a reply's body: `.json()`, `.text()`, `.bytes()`
    /// or `.chunk()` awaited, or `bytes_stream()`.
    fn reads(code: &str) -> Vec<usize> {
        let mut at = vec![];
        for m in [".json()", ".text()", ".bytes()", ".chunk()"] {
            for (i, _) in code.match_indices(m) {
                if code[i + m.len()..].trim_start().starts_with(".await") {
                    at.push(i);
                }
            }
        }
        at.extend(code.match_indices("bytes_stream()").map(|(i, _)| i));
        at
    }

    #[test]
    fn every_reply_is_read_under_a_limit() {
        // specs/020 FR-005. The chat relay streams a runtime's reply to Open
        // WebUI; what it may pass is the Open WebUI work's (PR #64). The
        // core's own reader is `core/outside.rs` (specs/037).
        // The core's relay streams the same way (`core/relay/mod.rs`).
        const EXEMPT: &[&str] = &[
            "limits.rs",
            "relay.rs",
            "core/outside.rs",
            "core/relay/mod.rs",
        ];
        assert!(!reads("r.json().await").is_empty(), "the scan finds a read");
        assert!(reads("s.bytes().map(f)").is_empty(), "not a str's bytes");
        let mut found = vec![];
        for (name, code) in sources() {
            // A file of tests alone is test code throughout.
            let tests = name.ends_with("/tests.rs") || name.starts_with("core/testing/");
            if !tests && !EXEMPT.contains(&name.as_str()) && !reads(&code).is_empty() {
                found.push(name);
            }
        }
        assert!(
            found.is_empty(),
            "read a reply through crate::limits, not directly: {found:?}"
        );
    }
    use axum::Router;
    use axum::body::Body;
    use axum::routing::get;

    /// A server with `/big` (announced), `/chunked` (unannounced, in
    /// pieces), `/exact` (exactly 4 KiB) and `/json`.
    async fn server() -> String {
        let chunked = || async {
            let parts = (0..16).map(|_| Ok::<_, std::io::Error>(vec![b'x'; 1024]));
            Body::from_stream(futures_util::stream::iter(parts))
        };
        let app = Router::new()
            .route("/big", get(|| async { vec![b'x'; 8192] }))
            .route("/chunked", get(chunked))
            .route("/exact", get(|| async { vec![b'x'; 4096] }))
            .route("/json", get(|| async { r#"{"ok":true}"# }));
        let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = l.local_addr().unwrap();
        tokio::spawn(async move { axum::serve(l, app).await });
        format!("http://{addr}")
    }

    async fn get_(url: &str) -> reqwest::Response {
        reqwest::get(url).await.unwrap()
    }

    #[tokio::test]
    async fn a_reply_over_its_limit_is_refused_never_cut() {
        let base = server().await;
        let e = read(get_(&format!("{base}/big")).await, 4096, "the test service")
            .await
            .unwrap_err();
        assert_eq!(e, "the reply from the test service was larger than 4 KB");
        assert!(is_too_large(&e));
        // Unannounced, in pieces: stopped once past the limit.
        let e = read(get_(&format!("{base}/chunked")).await, 4096, "s")
            .await
            .unwrap_err();
        assert!(is_too_large(&e), "{e}");
        // Exactly the limit is fine, unchanged.
        let b = read(get_(&format!("{base}/exact")).await, 4096, "s")
            .await
            .unwrap();
        assert_eq!(b, vec![b'x'; 4096]);
        let v = json(get_(&format!("{base}/json")).await, 4096, "s")
            .await
            .unwrap();
        assert_eq!(v["ok"], true);
        assert_eq!(
            text(get_(&format!("{base}/json")).await, 5, "s")
                .await
                .unwrap_err(),
            "the reply from s was larger than 5 bytes"
        );
        assert!(!is_too_large("upstream answered 500"));
        assert_eq!(
            too_large("x", 2 << 20),
            "the reply from x was larger than 2 MB"
        );
    }
}
