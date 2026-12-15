//! Outside text made plain (constitution VI; L-UNT-060, L-UNT-062): what
//! an outside service sent as markup, given to an agent as text. Two
//! features read markup (an encyclopedia's articles, a feed's items), so
//! the one way to strip it is the core's.
//!
//! - [`strip_tags`]: tags, `<script>` and `<style>` blocks removed,
//!   entities decoded, whitespace made single. Safe on any UTF-8.
//! - [`unescape`]: an entity decoded once (`&amp;lt;` is `&lt;`), the
//!   named few and numeric ones; anything else is left as it is.
//! - [`cut`]: at most `n` characters, marked when cut.

/// The most bytes between an entity's `&` and its `;`.
const ENTITY_MAX: usize = 10;

/// `s` with its entities decoded, in one pass.
pub fn unescape(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut rest = s;
    while let Some(i) = rest.find('&') {
        out.push_str(&rest[..i]);
        let after = &rest[i + 1..];
        // An entity's body is at most ten bytes, so its `;` is looked for
        // only in the next eleven: each `&` costs O(1), never a search of
        // the whole rest of the text (CWE-407). `;` is ASCII, so `e` is
        // a char boundary.
        let decoded = after
            .as_bytes()
            .iter()
            .take(ENTITY_MAX + 1)
            .position(|b| *b == b';')
            .and_then(|e| {
                let name = &after[..e];
                let c = match name {
                    "amp" => Some('&'),
                    "lt" => Some('<'),
                    "gt" => Some('>'),
                    "quot" => Some('"'),
                    "apos" | "#39" => Some('\''),
                    "nbsp" => Some(' '),
                    _ if name.starts_with("#x") || name.starts_with("#X") => {
                        u32::from_str_radix(&name[2..], 16)
                            .ok()
                            .and_then(char::from_u32)
                    }
                    _ if name.starts_with('#') => name[1..].parse().ok().and_then(char::from_u32),
                    _ => None,
                };
                c.map(|c| (c, e))
            });
        match decoded {
            Some((c, e)) => {
                out.push(c);
                rest = &after[e + 1..];
            }
            None => {
                out.push('&');
                rest = after;
            }
        }
    }
    out.push_str(rest);
    out
}

/// Whether `b` starts with the ASCII `pat`, ignoring ASCII case.
fn starts_with_ci(b: &[u8], pat: &str) -> bool {
    b.get(..pat.len())
        .is_some_and(|h| h.eq_ignore_ascii_case(pat.as_bytes()))
}

/// Text without tags, `<script>` and `<style>` blocks, its entities
/// decoded and its whitespace made single. Safe on any UTF-8: tag names
/// are matched as ASCII bytes, and text is only sliced at char
/// boundaries.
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

/// `s`, at most `n` characters, ending in `…` when cut.
pub fn cut(s: &str, n: usize) -> String {
    if s.chars().count() <= n {
        s.to_string()
    } else {
        format!("{}…", s.chars().take(n).collect::<String>())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn strip_tags_is_safe_on_any_utf8() {
        // L-UNT-062 (safely on any UTF-8)
        let html = "<p>caf\u{e9}</p><style>p{content:\"\u{e9}\u{2603}\u{1f600}\"}</style>\
                    <SCRIPT>let s='\u{130}\u{e9}';</SCRIPT>\u{130}stanbul <b>\u{2603}</b>";
        assert_eq!(strip_tags(html), "caf\u{e9} \u{130}stanbul \u{2603}");
        // Unclosed blocks and stray brackets never panic.
        assert_eq!(strip_tags("a<style>\u{e9}\u{e9}"), "a");
        assert_eq!(strip_tags("\u{e9}<script\u{e9}"), "\u{e9}");
        assert_eq!(strip_tags("<\u{e9}>x"), "x");
    }

    #[test]
    fn markup_becomes_plain_text() {
        // L-UNT-060 (markup and scripts stripped, whitespace collapsed)
        assert_eq!(
            strip_tags("<p>The <b>pier</b> is open &amp; busy.</p><script>x()</script>"),
            "The pier is open & busy."
        );
        assert_eq!(strip_tags("  lots   of\n space "), "lots of space");
    }

    #[test]
    fn entities_are_decoded_once() {
        assert_eq!(unescape("&amp;lt;b&amp;gt;"), "&lt;b&gt;");
        assert_eq!(unescape("&#65;&#x42;&nbsp;&apos;&#39;"), "AB ''");
        assert_eq!(unescape("a & b &bogus; &#xZZ; &"), "a & b &bogus; &#xZZ; &");
        assert_eq!(unescape("&#1114112;"), "&#1114112;", "no such character");
    }

    #[test]
    fn an_entity_body_is_at_most_ten_bytes() {
        assert_eq!(unescape("&amp;&#39;&#x41;&#X41;"), "&'AA");
        // Ten bytes between `&` and `;` decode; eleven do not.
        assert_eq!(unescape("&#000000065;"), "A");
        assert_eq!(unescape("&#x00000041;"), "A");
        assert_eq!(unescape("&#0000000065;"), "&#0000000065;");
        // A `;` further on is not this `&`'s end.
        assert_eq!(unescape("&amp is not;"), "&amp is not;");
        // `&` at the end, and multibyte text right after `&`.
        assert_eq!(unescape("a&"), "a&");
        assert_eq!(
            unescape("&\u{e9};&\u{1f600}\u{1f600}\u{1f600};x"),
            "&\u{e9};&\u{1f600}\u{1f600}\u{1f600};x"
        );
        assert_eq!(
            unescape("&\u{2603}\u{2603}\u{2603}\u{2603}&lt;"),
            "&\u{2603}\u{2603}\u{2603}\u{2603}<"
        );
        assert_eq!(unescape("&\u{e9}"), "&\u{e9}");
    }

    /// Runs `f` on its own thread and fails if it takes longer than
    /// `limit`, without waiting for it to finish.
    fn within<T: Send + 'static>(
        limit: std::time::Duration,
        f: impl FnOnce() -> T + Send + 'static,
    ) -> T {
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let _ = tx.send(f());
        });
        rx.recv_timeout(limit)
            .expect("took too long: work that should be linear in the input")
    }

    #[test]
    fn many_ampersands_without_a_semicolon_take_linear_time() {
        // CWE-407: each `&` looks at most eleven bytes ahead for its `;`,
        // never at the whole rest of the text. Two MiB of `&` with no `;`
        // took minutes when each `&` searched the remainder; it takes
        // milliseconds when each costs O(1). The limit is generous so a
        // slow machine never fails it.
        let limit = std::time::Duration::from_secs(10);
        let amps = "&".repeat(2 << 20);
        let out = within(limit, {
            let amps = amps.clone();
            move || unescape(&amps)
        });
        assert_eq!(out, amps);
        let page = format!("<p>{}</p>", "&".repeat(2 << 20));
        let out = within(limit, move || strip_tags(&page));
        assert_eq!(out.len(), 2 << 20);
        // A `;` only at the very end changes nothing.
        let tail = format!("{};", "&".repeat(2 << 20));
        let out = within(limit, {
            let tail = tail.clone();
            move || unescape(&tail)
        });
        assert_eq!(out, tail);
    }

    #[test]
    fn cut_marks_what_it_cuts_on_character_boundaries() {
        assert_eq!(cut("abc", 5), "abc");
        assert_eq!(cut(&"a".repeat(50), 10).chars().count(), 11);
        assert_eq!(cut("\u{e9}\u{e9}\u{e9}", 2), "\u{e9}\u{e9}…");
    }
}
