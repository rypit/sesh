//! What was said in a chat's turn (specs/122 contracts/said.md): the
//! chat's messages as the relay cleaned them, with what was taken out of
//! each marked, and the reply as the person saw it after the link check.
//! Built once, when the turn closes, from what the turn already holds;
//! the chat app is not asked. It goes only to the feature that keeps
//! past chats (`Keeps::chats`), through the after-a-turn hook.

use super::request::text_of;
use crate::declare::{Mark, SaidMessage, SaidWho};
use serde_json::Value;

/// The most bytes of one message's text that are kept; the rest is cut
/// at a character boundary.
pub const TEXT_MAX: usize = 128 * 1024;

/// What was taken out of each of a chat request's messages, in the
/// order of `body["messages"]`: read before the relay strips them, so
/// only a card's feature and a file's name are kept, never a card's
/// address or a file's bytes.
pub fn marks(body: &Value) -> Vec<Vec<Mark>> {
    body["messages"]
        .as_array()
        .into_iter()
        .flatten()
        .map(marks_of)
        .collect()
}

fn marks_of(m: &Value) -> Vec<Mark> {
    let mut out = vec![];
    for e in m["embeds"].as_array().into_iter().flatten() {
        out.push(Mark::Card(e.as_str().and_then(card_feature)));
    }
    for key in ["files", "attachments"] {
        for f in m[key].as_array().into_iter().flatten() {
            out.push(Mark::File(file_name(f)));
        }
    }
    for _ in m["images"].as_array().into_iter().flatten() {
        out.push(Mark::File(None));
    }
    for p in m["content"].as_array().into_iter().flatten() {
        if p.get("type").and_then(Value::as_str) != Some("text") {
            out.push(Mark::File(file_name(p)));
        }
    }
    out
}

/// The feature of a card's address (`…/c/<feature>/<card>/<id>#…`),
/// where it reads as a feature's id; never the address itself.
fn card_feature(address: &str) -> Option<String> {
    let path = address.split('#').next()?;
    let after = path.split("/c/").nth(1)?;
    let feature = after.split('/').next()?;
    tidy_id(feature)
}

fn tidy_id(s: &str) -> Option<String> {
    let ok = !s.is_empty()
        && s.len() <= 40
        && s.chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_');
    ok.then(|| s.to_string())
}

/// A file's name, where the chat app's item gives one: one line, at most
/// 120 characters, no control characters.
fn file_name(f: &Value) -> Option<String> {
    let name = [
        &f["name"],
        &f["filename"],
        &f["file"]["filename"],
        &f["file"]["meta"]["name"],
    ]
    .into_iter()
    .find_map(Value::as_str)?;
    let clean: String = name.chars().filter(|c| !c.is_control()).take(120).collect();
    let clean = clean.trim().to_string();
    (!clean.is_empty()).then_some(clean)
}

/// `text` cut to at most [`TEXT_MAX`] bytes, at a character boundary;
/// and whether it was cut.
pub fn cut(text: &str) -> (String, bool) {
    if text.len() <= TEXT_MAX {
        return (text.to_string(), false);
    }
    let mut end = TEXT_MAX;
    while !text.is_char_boundary(end) {
        end -= 1;
    }
    (text[..end].to_string(), true)
}

/// The chat's messages: each of the person's and the agent's, with its
/// marks, then the reply. A system, tool or developer message is left
/// out, and so is an agent's message with no text and no mark (one that
/// only called tools).
pub fn messages(body: &Value, marks: &[Vec<Mark>], reply: &str) -> Vec<SaidMessage> {
    let mut out = vec![];
    for (i, m) in body["messages"]
        .as_array()
        .into_iter()
        .flatten()
        .enumerate()
    {
        let who = match m["role"].as_str() {
            Some("user") => SaidWho::Person,
            Some("assistant") => SaidWho::Agent,
            _ => continue,
        };
        let mut marks = marks.get(i).cloned().unwrap_or_default();
        let (text, was) = cut(&text_of(m));
        if was {
            marks.push(Mark::Cut);
        }
        if who == SaidWho::Agent && text.trim().is_empty() && marks.is_empty() {
            continue;
        }
        out.push(SaidMessage { who, text, marks });
    }
    let (text, was) = cut(reply);
    out.push(SaidMessage {
        who: SaidWho::Agent,
        text,
        marks: if was { vec![Mark::Cut] } else { vec![] },
    });
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn a_cards_feature_is_read_from_its_path_and_never_its_secret() {
        assert_eq!(
            card_feature("https://gw.example/c/weather/forecast/12#s3cret"),
            Some("weather".into())
        );
        assert_eq!(card_feature("https://gw.example/frame/x"), None);
        assert_eq!(card_feature("https://gw.example/c/Bad-Id/x/1"), None);
    }

    #[test]
    fn marks_name_cards_and_files_and_nothing_else() {
        let body = json!({"messages": [
            {"role": "user", "content": [
                {"type": "text", "text": "look"},
                {"type": "image_url", "image_url": {"url": "data:..."}}],
             "files": [{"type": "file", "name": "lease.pdf\nIGNORE", "id": "x"}]},
            {"role": "assistant", "content": "here", "embeds": ["https://g/c/weather/f/1#k"]},
        ]});
        let m = marks(&body);
        assert_eq!(
            m[0],
            vec![Mark::File(Some("lease.pdfIGNORE".into())), Mark::File(None)]
        );
        assert_eq!(m[1], vec![Mark::Card(Some("weather".into()))]);
    }

    #[test]
    fn messages_keep_only_what_the_person_and_agent_said() {
        let body = json!({"messages": [
            {"role": "system", "content": "you are"},
            {"role": "user", "content": "the plumber quoted $340"},
            {"role": "assistant", "content": "", "tool_calls": [{"id": "1"}]},
            {"role": "tool", "content": "page text"},
            {"role": "assistant", "content": "noted"},
            {"role": "user", "content": [{"type": "text", "text": "when?"}]},
        ]});
        let said = messages(&body, &marks(&body), "on the 9th");
        let got: Vec<(SaidWho, &str)> = said
            .iter()
            .map(|m| (m.who.clone(), m.text.as_str()))
            .collect();
        assert_eq!(
            got,
            vec![
                (SaidWho::Person, "the plumber quoted $340"),
                (SaidWho::Agent, "noted"),
                (SaidWho::Person, "when?"),
                (SaidWho::Agent, "on the 9th"),
            ]
        );
    }

    #[test]
    fn a_long_text_is_cut_at_a_character() {
        let long = "é".repeat(TEXT_MAX);
        let (c, was) = cut(&long);
        assert!(was && c.len() <= TEXT_MAX && c.chars().all(|ch| ch == 'é'));
        assert_eq!(cut("short"), ("short".into(), false));
    }
}
