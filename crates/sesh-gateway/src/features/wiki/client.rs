//! wiki's seam (constitution VIII; ADR 0043 d9): the one module that
//! reaches kiwix-serve, through the core's `cx.outside` only. It asks the
//! library's OpenSearch XML for a search and an article's HTML by its
//! path, and makes both plain text. Every reply is read whole under its
//! limit by the core, never cut; an article's text is cut here, and says
//! so.

use crate::core::cx::{Cx, Refusal};
use crate::core::declare::{Hosts, Outside, Words};
use crate::core::outside::Req;
use serde_json::{Value, json};

/// kiwix-serve, on the gateway's `search` network unless the operator
/// puts it elsewhere (a test stack's fakes).
pub const KIWIX: Outside = Outside {
    component: "kiwix",
    hosts: Hosts::At("http://kiwix:8080"),
    reply_max: 2 << 20,
    secs: 15,
};

/// Where the library's articles are.
const CONTENT: &str = "/content/";

/// The most bytes of an article's text the agent gets.
pub const ARTICLE_CAP: usize = 20_000;

const FAILED: Words = Words::new("The encyclopedia answered with an error; nothing was found.");

/// The first `limit` results for `query`: title, path and snippet.
pub async fn search(cx: &Cx<'_>, query: &str, limit: usize) -> Result<Value, Refusal> {
    let n = limit.to_string();
    let r = cx
        .outside
        .call(
            KIWIX.component,
            "/search",
            &[("pattern", query), ("format", "xml"), ("pageLength", &n)],
            Req::default(),
        )
        .await?;
    if !r.success() {
        return Err(Refusal::Outside(FAILED));
    }
    Ok(results(&String::from_utf8_lossy(&r.body), limit))
}

/// The article at `path` (already an [`article_path`]), as title and text;
/// `asked` is the path as the agent gave it.
pub async fn article(cx: &Cx<'_>, path: &str, asked: &str) -> Result<Value, Refusal> {
    let r = cx
        .outside
        .call(KIWIX.component, path, &[], Req::default())
        .await?;
    match r.status {
        404 => Err(Refusal::NotFound),
        _ if !r.success() => Err(Refusal::Outside(FAILED)),
        _ => Ok(page(asked, &String::from_utf8_lossy(&r.body), ARTICLE_CAP)),
    }
}

/// An article's path as the library has it: relative to its content,
/// with no traversal, address, query or fragment. `None` for anything
/// else (L-EGR-052).
pub fn article_path(path: &str) -> Option<String> {
    let bad = path.contains("..")
        || path.contains("://")
        || path.starts_with('/')
        || path.contains(['?', '#', '\\'])
        || path.chars().any(char::is_control);
    (!bad).then(|| format!("{CONTENT}{path}"))
}

/// The text inside the first `<name>…</name>` of `block`.
fn tag<'a>(block: &'a str, name: &str) -> &'a str {
    let open = format!("<{name}>");
    let close = format!("</{name}>");
    block
        .find(&open)
        .and_then(|s| {
            let rest = &block[s + open.len()..];
            rest.find(&close).map(|e| &rest[..e])
        })
        .unwrap_or("")
}

fn unescape(s: &str) -> String {
    s.replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&#39;", "'")
        .replace("&amp;", "&")
}

/// kiwix-serve's OpenSearch XML (`<item><title/><link/><description/>`)
/// as results: title, the article's path, and the snippet as text.
pub fn results(xml: &str, limit: usize) -> Value {
    Value::Array(
        xml.split("<item>")
            .skip(1)
            .take(limit)
            .map(|block| {
                let link = unescape(tag(block, "link"));
                json!({
                    "title": unescape(tag(block, "title")),
                    "path": link.trim_start_matches(CONTENT),
                    "snippet": strip_tags(&unescape(tag(block, "description"))),
                })
            })
            .collect(),
    )
}

/// Whether `b` starts with the ASCII `pat`, ignoring ASCII case.
fn starts_with_ci(b: &[u8], pat: &str) -> bool {
    b.get(..pat.len())
        .is_some_and(|h| h.eq_ignore_ascii_case(pat.as_bytes()))
}

/// Text without tags, `<script>` and `<style>` blocks, its whitespace
/// made single. Safe on any UTF-8: tag names are matched as ASCII bytes,
/// and text is only sliced at char boundaries.
pub fn strip_tags(html: &str) -> String {
    let mut out = String::with_capacity(html.len());
    let mut in_tag = false;
    let mut skip_until: Option<&str> = None;
    let bytes = html.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        if let Some(end) = skip_until {
            if starts_with_ci(&bytes[i..], end) {
                i += end.len();
                skip_until = None;
            } else {
                i += 1;
            }
            continue;
        }
        if starts_with_ci(&bytes[i..], "<script") {
            skip_until = Some("</script>");
            continue;
        }
        if starts_with_ci(&bytes[i..], "<style") {
            skip_until = Some("</style>");
            continue;
        }
        // `i` is on a char boundary here (skipping ends after an ASCII
        // pattern); if it ever weren't, stop rather than panic.
        let Some(c) = html.get(i..).and_then(|r| r.chars().next()) else {
            break;
        };
        match c {
            '<' => in_tag = true,
            '>' => {
                in_tag = false;
                out.push(' ');
            }
            _ if !in_tag => out.push(c),
            _ => {}
        }
        i += c.len_utf8();
    }
    let text = unescape(&out);
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// An article's HTML as title and text, the text at most `cap` bytes and
/// ending in " …" when cut. With no title, the path stands for one.
pub fn page(path: &str, html: &str, cap: usize) -> Value {
    let title = strip_tags(tag(html, "title"));
    let mut text = strip_tags(html);
    if text.len() > cap {
        let mut end = cap;
        while !text.is_char_boundary(end) {
            end -= 1;
        }
        text.truncate(end);
        text.push_str(" …");
    }
    json!({"title": if title.is_empty() { path.to_string() } else { title }, "text": text})
}
