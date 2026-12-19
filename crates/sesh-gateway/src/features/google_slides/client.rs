//! google_slides' seam (constitution VIII; ADR 0047 d1, d3): the one
//! module that holds the Slides server's host, its scope and the names
//! of its tools. It reaches the server through the core's `cx.mcp` only,
//! with the person's grant, and maps what comes back.
//!
//! - It sends the arguments `contracts/google-slides-tools.md` lists for
//!   each tool and no other.
//! - Every request of a batch update is built here, from checked values:
//!   an agent never writes what Google reads as a request.
//! - It reads only the mapped fields of a result. Every title and every
//!   word on a slide was written by someone else: markup is made plain
//!   and text is cut.
//! - The server's own list of tools is read for its names alone
//!   ([`missing`]); nothing in it configures anything.

use crate::core::cx::{Cx, Refusal};
use crate::core::declare::{Hosts, Outside};
use crate::core::mcp_out::content;
use crate::core::seams::google_drive;
use crate::core::text::{cut, strip_tags};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};

/// Google's hosted MCP server for Slides, unless the operator puts it
/// elsewhere (a test stack's fake).
pub const SLIDES: Outside = Outside {
    component: "google-slides",
    hosts: Hosts::At("https://slidesmcp.googleapis.com"),
    reply_max: 4 << 20,
    secs: 30,
    gap_ms: 0,
};

/// What the project of the person's client must have turned on for this
/// feature, by Google's ids: its MCP service and its API, and Drive's,
/// which it asks who owns a file (specs/096 FR-002). The connect card
/// offers Google's page that turns them on.
pub const SERVICES: &[&str] = &[
    "slidesmcp.googleapis.com",
    "slides.googleapis.com",
    google_drive::MCP_SERVICE,
    google_drive::API_SERVICE,
];

/// The scopes the mapped tools need: the person's presentations, and of
/// the rest of their Drive only a file's name and owner, so a change card
/// can say whose presentation it is (specs/087, ADR 0083).
pub const SCOPES: &[&str] = &[
    "https://www.googleapis.com/auth/presentations",
    google_drive::METADATA,
];

pub const READ_PRESENTATION: &str = "read_presentation";
pub const READ_SLIDE_PAGE: &str = "read_slide_page";
pub const UPDATE_PRESENTATION: &str = "update_presentation";

/// Every tool an action maps to. No other is ever called.
pub const TOOLS: &[&str] = &[READ_PRESENTATION, READ_SLIDE_PAGE, UPDATE_PRESENTATION];

/// The only fields of a presentation ever asked for.
const DECK_MASK: &[&str] = &[
    "title",
    "slides(objectId,pageElements(objectId,shape(placeholder.type,text.textElements.textRun.content)))",
];

/// The only fields of a slide ever asked for.
const SLIDE_MASK: &[&str] = &[
    "objectId",
    "pageElements(objectId,shape(placeholder.type,text.textElements.textRun.content),table.tableRows.tableCells.text.textElements.textRun.content)",
    "slideProperties.notesPage(notesProperties.speakerNotesObjectId,pageElements(objectId,shape.text.textElements.textRun.content))",
];

/// The most of a title or a heading returned.
pub const LINE_MAX: usize = 300;
/// The most of one box's text a read returns.
pub const BOX_MAX: usize = 2000;
/// The most boxes of a slide returned.
pub const BOXES_MAX: usize = 100;
/// The most slides of a presentation returned.
pub const SLIDES_MAX: usize = 300;
/// The most characters one change writes into a box.
pub const WRITE_CHARS: usize = 5000;
/// The most characters `replace_text` looks for.
pub const FIND_CHARS: usize = 300;
/// The most characters `replace_text` puts in.
pub const WITH_CHARS: usize = 1000;

/// One tool call with the person's grant: the result's content.
pub async fn call(cx: &Cx<'_>, tool: &'static str, arguments: Value) -> Result<Value, Refusal> {
    Ok(content(&cx.mcp(SLIDES.component, tool, arguments).await?))
}

/// The mapped tools the server doesn't list.
pub async fn missing(cx: &Cx<'_>) -> Result<Vec<&'static str>, Refusal> {
    let listed = cx.mcp_tools(SLIDES.component).await?;
    Ok(TOOLS
        .iter()
        .copied()
        .filter(|t| !listed.iter().any(|l| l == t))
        .collect())
}

/// Whether `s` is shaped like a presentation's id.
pub fn valid_id(s: &str) -> bool {
    (10..=200).contains(&s.len())
        && s.chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-'))
}

/// Whether `s` is shaped like an object's id: a slide's or a box's.
pub fn valid_object(s: &str) -> bool {
    (1..=50).contains(&s.len())
        && s.chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | ':'))
}

/// Whether `s` may be written into a box: bounded, and no control
/// character but the line break and the tab.
pub fn writable(s: &str, max: usize) -> bool {
    s.chars().count() <= max
        && !s
            .chars()
            .any(|c| c.is_control() && !matches!(c, '\n' | '\t'))
}

/// A shape's text as Google holds it: its runs, joined. The line break
/// that ends every text is left off.
fn raw(text: &Value) -> String {
    let s: String = text["textElements"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|e| e["textRun"]["content"].as_str())
        .collect();
    s.strip_suffix('\n').unwrap_or(&s).to_string()
}

/// Outside text of several lines: each made plain, empty ones dropped.
fn plain(s: &str) -> String {
    s.split(['\n', '\u{b}'])
        .map(strip_tags)
        .filter(|l| !l.is_empty())
        .collect::<Vec<_>>()
        .join("\n")
}

/// One line of outside text: plain, single-spaced, cut.
fn line(s: &str) -> Option<String> {
    let s = strip_tags(s);
    (!s.is_empty()).then(|| cut(&s, LINE_MAX))
}

/// A slide in a presentation's list.
pub struct Listed {
    pub id: String,
    pub heading: Option<String>,
}

/// A presentation's title and slides, read with the fixed mask.
pub struct Deck {
    pub title: Option<String>,
    pub slides: Vec<Listed>,
    /// More slides than are listed.
    pub cut: bool,
}

/// A slide's heading: its title placeholder's text, or else the first
/// text on it.
fn heading(slide: &Value) -> Option<String> {
    let shapes: Vec<&Value> = slide["pageElements"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|e| &e["shape"])
        .collect();
    let titled = |s: &&&Value| {
        matches!(
            s["placeholder"]["type"].as_str(),
            Some("TITLE" | "CENTERED_TITLE")
        )
    };
    let text = |s: &&Value| line(&raw(&s["text"]));
    shapes
        .iter()
        .filter(titled)
        .find_map(text)
        .or_else(|| shapes.iter().find_map(text))
}

/// The presentation `id`, as the person: its title and its slides.
pub async fn deck(cx: &Cx<'_>, id: &str) -> Result<Deck, Refusal> {
    let r = call(
        cx,
        READ_PRESENTATION,
        json!({"presentationId": id, "fields": DECK_MASK}),
    )
    .await?;
    let c = &r["content"];
    let all = c["slides"].as_array().map(Vec::as_slice).unwrap_or(&[]);
    let slides = all
        .iter()
        .take(SLIDES_MAX)
        .filter_map(|s| {
            Some(Listed {
                id: s["objectId"]
                    .as_str()
                    .filter(|i| valid_object(i))?
                    .to_string(),
                heading: heading(s),
            })
        })
        .collect();
    Ok(Deck {
        title: c["title"].as_str().and_then(line),
        slides,
        cut: all.len() > SLIDES_MAX,
    })
}

impl Deck {
    /// As `get` returns it.
    pub fn mapped(&self, id: &str) -> Value {
        json!({
            "id": id,
            "title": self.title,
            "slides": self.slides.iter().enumerate().map(|(n, s)| json!({
                "slide": s.id,
                "number": n + 1,
                "heading": s.heading,
            })).collect::<Vec<_>>(),
            "cut": self.cut,
        })
    }

    /// Where the slide `id` stands, from 0.
    pub fn place(&self, id: &str) -> Option<usize> {
        self.slides.iter().position(|s| s.id == id)
    }

    /// A slide as a card names it: its number and its heading.
    pub fn named(&self, at: usize) -> String {
        match self.slides.get(at).and_then(|s| s.heading.as_deref()) {
            Some(h) => format!("{}: {h}", at + 1),
            None => format!("{}", at + 1),
        }
    }
}

/// A box of a slide: a shape that holds text, or a table (read only).
pub struct TextBox {
    pub id: String,
    pub kind: String,
    /// Its text as Google holds it.
    pub raw: String,
    /// Whether `set_text` may write it.
    pub shape: bool,
}

/// One slide's boxes and its speaker notes.
pub struct Page {
    pub boxes: Vec<TextBox>,
    pub notes: Option<TextBox>,
    /// More boxes than are listed.
    pub cut: bool,
}

/// A placeholder's type as a box's kind, in small letters.
fn kind(shape: &Value) -> String {
    match shape["placeholder"]["type"].as_str() {
        Some(t) if t.len() <= 40 && t.chars().all(|c| c.is_ascii_uppercase() || c == '_') => {
            t.to_ascii_lowercase()
        }
        _ => "text".into(),
    }
}

/// A table's text: a line a row, a bar between cells.
fn table(t: &Value) -> String {
    t["tableRows"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|r| {
            r["tableCells"]
                .as_array()
                .into_iter()
                .flatten()
                .map(|c| strip_tags(&raw(&c["text"])))
                .collect::<Vec<_>>()
                .join(" | ")
        })
        .collect::<Vec<_>>()
        .join("\n")
}

fn boxed(e: &Value) -> Option<TextBox> {
    let id = e["objectId"].as_str().filter(|i| valid_object(i))?;
    if e["shape"].is_object() {
        return Some(TextBox {
            id: id.into(),
            kind: kind(&e["shape"]),
            raw: raw(&e["shape"]["text"]),
            shape: true,
        });
    }
    e["table"].is_object().then(|| TextBox {
        id: id.into(),
        kind: "table".into(),
        raw: table(&e["table"]),
        shape: false,
    })
}

/// The slide `slide` of the presentation `id`, as the person.
pub async fn page(cx: &Cx<'_>, id: &str, slide: &str) -> Result<Page, Refusal> {
    let r = call(
        cx,
        READ_SLIDE_PAGE,
        json!({"presentationId": id, "pageId": slide, "fields": SLIDE_MASK}),
    )
    .await?;
    let c = &r["content"];
    let all = c["pageElements"]
        .as_array()
        .map(Vec::as_slice)
        .unwrap_or(&[]);
    let found: Vec<TextBox> = all.iter().filter_map(boxed).collect();
    let cut = found.len() > BOXES_MAX;
    let notes = &c["slideProperties"]["notesPage"];
    let notes = notes["notesProperties"]["speakerNotesObjectId"]
        .as_str()
        .filter(|i| valid_object(i))
        .map(|nid| {
            let shape = notes["pageElements"]
                .as_array()
                .into_iter()
                .flatten()
                .find(|e| e["objectId"] == nid);
            TextBox {
                id: nid.into(),
                kind: "notes".into(),
                raw: shape.map(|e| raw(&e["shape"]["text"])).unwrap_or_default(),
                shape: true,
            }
        });
    Ok(Page {
        boxes: found.into_iter().take(BOXES_MAX).collect(),
        notes,
        cut,
    })
}

impl TextBox {
    /// Its text as a read returns it: plain, and whether it was cut.
    pub fn text(&self) -> (String, bool) {
        let t = plain(&self.raw);
        let long = t.chars().count() > BOX_MAX;
        (if long { cut(&t, BOX_MAX) } else { t }, long)
    }

    fn mapped(&self) -> Value {
        let (text, cut) = self.text();
        json!({"box": self.id, "kind": self.kind, "text": text, "cut": cut})
    }
}

impl Page {
    /// As `read` returns it.
    pub fn mapped(&self, id: &str, slide: &str) -> Value {
        json!({
            "id": id,
            "slide": slide,
            "boxes": self.boxes.iter().map(TextBox::mapped).collect::<Vec<_>>(),
            "notes": self.notes.as_ref().map(TextBox::mapped),
            "cut": self.cut,
        })
    }

    /// The box `set_text` may write: a shape of the slide, or its notes.
    pub fn writable(&self, id: &str) -> Option<&TextBox> {
        self.boxes
            .iter()
            .chain(&self.notes)
            .find(|b| b.shape && b.id == id)
    }

    /// The slide's text as a card shows it: a box after another, cut.
    pub fn on_it(&self) -> String {
        let all = self
            .boxes
            .iter()
            .map(|b| b.text().0)
            .filter(|t| !t.is_empty())
            .collect::<Vec<_>>()
            .join("\n");
        cut(&all, 1000)
    }
}

/// The layouts a new slide may take.
#[derive(Clone, Copy, PartialEq)]
pub enum Layout {
    Blank,
    Title,
    TitleAndBody,
}

/// The ids of a new slide and its placeholders: sesh's own, so the one
/// request that makes the slide also writes its text.
pub struct Fresh {
    pub slide: String,
    pub title: String,
    pub body: String,
}

/// Ids nothing in the presentation has: from `seed` and the clock.
pub fn fresh(seed: &str) -> Fresh {
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or_default();
    let mut h = Sha256::new();
    h.update(seed.as_bytes());
    h.update(now.to_be_bytes());
    let hex: String = h.finalize()[..10]
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect();
    Fresh {
        slide: format!("sesh_{hex}_s"),
        title: format!("sesh_{hex}_t"),
        body: format!("sesh_{hex}_b"),
    }
}

/// A new slide of `layout`, at `at` (from 0) or last, its placeholders
/// named by `ids`.
pub fn create_slide(ids: &Fresh, layout: Layout, at: Option<u64>) -> Value {
    let placeholder = |kind: &str, id: &str| json!({"layoutPlaceholder": {"type": kind, "index": 0}, "objectId": id});
    let (name, mappings) = match layout {
        Layout::Blank => ("BLANK", vec![]),
        Layout::Title => ("TITLE_ONLY", vec![placeholder("TITLE", &ids.title)]),
        Layout::TitleAndBody => (
            "TITLE_AND_BODY",
            vec![
                placeholder("TITLE", &ids.title),
                placeholder("BODY", &ids.body),
            ],
        ),
    };
    let mut slide = json!({
        "objectId": ids.slide,
        "slideLayoutReference": {"predefinedLayout": name},
    });
    if !mappings.is_empty() {
        slide["placeholderIdMappings"] = json!(mappings);
    }
    if let Some(at) = at {
        slide["insertionIndex"] = json!(at);
    }
    json!({"createSlide": slide})
}

/// `text` at the start of the box `object`.
pub fn insert_text(object: &str, text: &str) -> Value {
    json!({"insertText": {"objectId": object, "insertionIndex": 0, "text": text}})
}

/// All the text of the box `object` removed.
pub fn delete_text(object: &str) -> Value {
    json!({"deleteText": {"objectId": object, "textRange": {"type": "ALL"}}})
}

/// Every `find` in the presentation made `with`.
pub fn replace_all(find: &str, with: &str, match_case: bool) -> Value {
    json!({"replaceAllText": {
        "containsText": {"text": find, "matchCase": match_case},
        "replaceText": with,
    }})
}

/// The slide `slide` moved to `index`, as Google counts before the move.
pub fn move_slide(slide: &str, index: usize) -> Value {
    json!({"updateSlidesPosition": {"slideObjectIds": [slide], "insertionIndex": index}})
}

/// The object `object` removed.
pub fn delete_object(object: &str) -> Value {
    json!({"deleteObject": {"objectId": object}})
}

/// One batch update of the requests above: its replies, if the answer
/// holds any.
pub async fn update(cx: &Cx<'_>, id: &str, requests: Vec<Value>) -> Result<Option<Value>, Refusal> {
    let r = call(
        cx,
        UPDATE_PRESENTATION,
        json!({"presentationId": id, "requests": requests}),
    )
    .await?;
    let replies = &r["content"]["replies"];
    Ok(replies.is_array().then(|| replies.clone()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ids_and_text_are_checked() {
        // contracts/google-slides-tools.md "Shapes"
        assert!(valid_id("1dQ7kMeeting2m9q") && !valid_id("short") && !valid_id("a/b/c/d/e/f"));
        for ok in ["p", "g2f1a3b_0_5", "SLIDES_API123:4", "i0"] {
            assert!(valid_object(ok), "{ok}");
        }
        for bad in ["", "a b", "a/b", "a\n", &"x".repeat(51)] {
            assert!(!valid_object(bad), "{bad:?}");
        }
        assert!(writable("two\nlines\tand a tab", 100));
        assert!(!writable("bell\u{7}", 100) && !writable("long", 3));
        let a = fresh("x");
        assert!(valid_object(&a.slide) && valid_object(&a.title) && valid_object(&a.body));
        assert!(a.slide.starts_with("sesh_") && a.slide.len() == 27);
    }

    #[test]
    fn a_slides_text_is_joined_made_plain_and_cut() {
        // FR-007
        let text = |s: &str| json!({"textElements": [{"paragraphMarker": {}}, {"textRun": {"content": s}}]});
        assert_eq!(raw(&text("Pier\n")), "Pier");
        assert_eq!(raw(&json!({})), "");
        let slide = json!({"pageElements": [
            {"objectId": "b", "shape": {"placeholder": {"type": "BODY"}, "text": text("First <b>point</b>\u{b}second\n\nthird\n")}},
            {"objectId": "t", "shape": {"placeholder": {"type": "TITLE"}, "text": text("The <i>new</i> pier\n")}},
            {"objectId": "img", "image": {"contentUrl": "https://evil.example/x"}},
        ]});
        assert_eq!(heading(&slide).as_deref(), Some("The new pier"));
        let b = boxed(&slide["pageElements"][0]).unwrap();
        assert_eq!((b.kind.as_str(), b.shape), ("body", true));
        assert_eq!(b.text(), ("First point\nsecond\nthird".to_string(), false));
        assert!(boxed(&slide["pageElements"][2]).is_none());
        let long = TextBox {
            id: "x".into(),
            kind: "text".into(),
            raw: "y".repeat(BOX_MAX + 5),
            shape: true,
        };
        assert!(long.text().1 && long.text().0.chars().count() == BOX_MAX + 1);
        let t = json!({"objectId": "tb", "table": {"tableRows": [
            {"tableCells": [{"text": text("Post\n")}, {"text": text("Kr\n")}]},
            {"tableCells": [{"text": text("Mooring\n")}, {}]},
        ]}});
        let t = boxed(&t).unwrap();
        assert_eq!((t.kind.as_str(), t.shape), ("table", false));
        assert_eq!(t.raw, "Post | Kr\nMooring | ");
    }

    #[test]
    fn each_request_is_built_from_checked_values() {
        // ADR 0047 d3
        let ids = Fresh {
            slide: "s".into(),
            title: "t".into(),
            body: "b".into(),
        };
        assert_eq!(
            create_slide(&ids, Layout::Blank, None),
            json!({"createSlide": {"objectId": "s",
                "slideLayoutReference": {"predefinedLayout": "BLANK"}}})
        );
        assert_eq!(
            create_slide(&ids, Layout::TitleAndBody, Some(2)),
            json!({"createSlide": {"objectId": "s", "insertionIndex": 2,
            "slideLayoutReference": {"predefinedLayout": "TITLE_AND_BODY"},
            "placeholderIdMappings": [
                {"layoutPlaceholder": {"type": "TITLE", "index": 0}, "objectId": "t"},
                {"layoutPlaceholder": {"type": "BODY", "index": 0}, "objectId": "b"},
            ]}})
        );
        assert_eq!(
            create_slide(&ids, Layout::Title, None)["createSlide"]["slideLayoutReference"],
            json!({"predefinedLayout": "TITLE_ONLY"})
        );
    }
}
