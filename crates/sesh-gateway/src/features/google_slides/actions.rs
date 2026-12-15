//! google_slides' handlers: each checks its typed arguments, makes its
//! tool call through the seam and maps the result.
//!
//! A change is one batch update of requests the seam builds: a slide
//! added with its text, a box's text replaced, a text replaced
//! everywhere, a slide moved, a slide removed. None is a request an
//! agent wrote (ADR 0047 d3).

use super::client::{self, Layout};
use crate::core::cx::{Cx, Outcome, Refusal};
use crate::core::declare::{Described, Shows, Words};
use crate::core::input::NoArgs;
use crate::core::seams::google_drive;
use futures_util::future::BoxFuture;
use schemars::JsonSchema;
use serde::Deserialize;
use serde_json::{Value, json};

/// `get`'s arguments.
#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ById {
    /// The presentation's id: as a Drive search gives it, or the long
    /// part of its link after `/d/`.
    #[schemars(length(min = 1, max = 200))]
    pub id: String,
}

/// `read`'s and `remove_slide`'s arguments.
#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct OnSlide {
    #[schemars(length(min = 1, max = 200))]
    pub id: String,
    /// The slide's id, as google_slides.get gives it.
    #[schemars(length(min = 1, max = 50))]
    pub slide: String,
}

/// A new slide's layout.
#[derive(Clone, Copy, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum NewLayout {
    Blank,
    Title,
    TitleAndBody,
}

/// `add_slide`'s arguments.
#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct AddSlide {
    #[schemars(length(min = 1, max = 200))]
    pub id: String,
    /// `blank`, `title` (a title alone) or `title_and_body`.
    pub layout: NewLayout,
    /// The slide's title (not with `blank`).
    #[schemars(length(max = 300))]
    pub title: Option<String>,
    /// The slide's body, a line a point (only with `title_and_body`).
    #[schemars(length(max = 5000))]
    pub body: Option<String>,
    /// The number of the slide it goes in front of (last if left out).
    #[schemars(range(min = 1, max = 1000))]
    pub before: Option<u64>,
}

/// `set_text`'s arguments.
#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct SetText {
    #[schemars(length(min = 1, max = 200))]
    pub id: String,
    #[schemars(length(min = 1, max = 50))]
    pub slide: String,
    /// The box's id, as google_slides.read gives it (the notes' too).
    #[serde(rename = "box")]
    #[schemars(length(min = 1, max = 50))]
    pub shape: String,
    /// The box's new text, all of it; empty text empties the box.
    #[schemars(length(max = 5000))]
    pub text: String,
}

/// `replace_text`'s arguments.
#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Replace {
    #[schemars(length(min = 1, max = 200))]
    pub id: String,
    /// The text looked for, on every slide.
    #[schemars(length(min = 1, max = 300))]
    pub find: String,
    /// What each one becomes.
    #[schemars(length(max = 1000))]
    pub with: String,
    /// Capitals must match too (they must, if left out).
    pub match_case: Option<bool>,
}

/// `move_slide`'s arguments.
#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Move {
    #[schemars(length(min = 1, max = 200))]
    pub id: String,
    #[schemars(length(min = 1, max = 50))]
    pub slide: String,
    /// The place it ends at, from 1; past the last is last.
    #[schemars(range(min = 1, max = 1000))]
    pub to: u64,
}

const BAD_ID: Words = Words::new(
    "That is not a presentation's id: it is the long part of its link after /d/, as a Drive search gives it.",
);
const BAD_SLIDE: Words =
    Words::new("That is not a slide's id; google_slides.get gives each slide's.");
const BAD_BOX: Words = Words::new("That is not a box's id; google_slides.read gives each box's.");
const NO_SLIDE: Words = Words::new(
    "The presentation has no slide with that id; google_slides.get gives them. Nothing was done.",
);
const NO_BOX: Words = Words::new(
    "The slide has no text box with that id; google_slides.read gives them. Nothing was done.",
);
const BAD_TEXT: Words = Words::new(
    "That text can't be written: at most 5,000 characters, and no control character but a line break.",
);
const BAD_TITLE: Words = Words::new("A title is one line of at most 300 characters.");
const NO_PLACE: Words = Words::new(
    "That layout has no place for it: a title needs title or title_and_body, a body needs title_and_body.",
);
const BAD_FIND: Words = Words::new(
    "Say what to look for (at most 300 characters) and what it becomes (at most 1,000).",
);
const UNREADABLE: Words = Words::new("Google Slides sent an answer that could not be read.");

fn id(s: &str) -> Result<(), Refusal> {
    if client::valid_id(s) {
        Ok(())
    } else {
        Err(Refusal::Invalid(BAD_ID))
    }
}

fn slide(s: &str) -> Result<(), Refusal> {
    if client::valid_object(s) {
        Ok(())
    } else {
        Err(Refusal::Invalid(BAD_SLIDE))
    }
}

/// A batch update's replies, or the fixed words for an answer without.
async fn update(cx: &Cx<'_>, id: &str, requests: Vec<Value>) -> Result<Value, Refusal> {
    client::update(cx, id, requests)
        .await?
        .ok_or(Refusal::Outside(UNREADABLE))
}

pub fn get<'a>(cx: &'a mut Cx<'_>, a: ById) -> BoxFuture<'a, Result<Outcome, Refusal>> {
    Box::pin(async move {
        id(&a.id)?;
        let deck = client::deck(cx, &a.id).await?;
        Ok(Outcome::result(deck.mapped(&a.id)))
    })
}

pub fn read<'a>(cx: &'a mut Cx<'_>, a: OnSlide) -> BoxFuture<'a, Result<Outcome, Refusal>> {
    Box::pin(async move {
        id(&a.id)?;
        slide(&a.slide)?;
        let page = client::page(cx, &a.id, &a.slide).await?;
        Ok(Outcome::result(page.mapped(&a.id, &a.slide)))
    })
}

pub fn status<'a>(cx: &'a mut Cx<'_>, _: NoArgs) -> BoxFuture<'a, Result<Outcome, Refusal>> {
    Box::pin(async move {
        let s = cx.grant().status().await?;
        // The server lists its tools to anyone; when it can't be asked,
        // the rest is still said.
        let (listed, missing) = match client::missing(cx).await {
            Ok(m) => (true, m),
            Err(_) => (false, vec![]),
        };
        Ok(Outcome::result(json!({
            "client": s.client,
            "connected": s.connected,
            "server": listed,
            "missing": missing,
        })))
    })
}

/// The row every change's card starts with: the presentation as Google
/// names it, never as the call does. Read as the person.
/// The file's title and who owns it, the first two rows of every
/// change card (specs/087).
async fn titled(cx: &Cx<'_>, id: &str) -> Result<(client::Deck, [Described; 2]), Refusal> {
    self::id(id)?;
    let deck = client::deck(cx, id).await?;
    let row = Described {
        label: Words::new("Presentation"),
        value: deck.title.clone().unwrap_or_default(),
        kind: Shows::Line,
    };
    Ok((deck, [row, google_drive::owner_row(cx, id).await?]))
}

fn or_empty(text: String) -> String {
    if text.trim().is_empty() {
        "(empty)".into()
    } else {
        text
    }
}

/// A new slide as checked: its layout, title and body, and where.
struct Adding<'a> {
    layout: Layout,
    title: Option<&'a str>,
    body: Option<&'a str>,
    at: Option<u64>,
}

fn adding(a: &AddSlide) -> Result<Adding<'_>, Refusal> {
    id(&a.id)?;
    let layout = match a.layout {
        NewLayout::Blank => Layout::Blank,
        NewLayout::Title => Layout::Title,
        NewLayout::TitleAndBody => Layout::TitleAndBody,
    };
    let title = a.title.as_deref().map(str::trim).filter(|t| !t.is_empty());
    let body = a.body.as_deref().filter(|b| !b.trim().is_empty());
    if title.is_some_and(|t| !client::writable(t, client::LINE_MAX) || t.contains('\n')) {
        return Err(Refusal::Invalid(BAD_TITLE));
    }
    if body.is_some_and(|b| !client::writable(b, client::WRITE_CHARS)) {
        return Err(Refusal::Invalid(BAD_TEXT));
    }
    if (title.is_some() && layout == Layout::Blank)
        || (body.is_some() && layout != Layout::TitleAndBody)
    {
        return Err(Refusal::Invalid(NO_PLACE));
    }
    Ok(Adding {
        layout,
        title,
        body,
        at: a.before.map(|n| n - 1),
    })
}

pub fn check_add_slide<'a>(_: &'a mut Cx<'_>, a: AddSlide) -> BoxFuture<'a, Result<(), Refusal>> {
    Box::pin(async move { adding(&a).map(|_| ()) })
}

pub fn about_add_slide<'a>(
    cx: &'a mut Cx<'_>,
    a: AddSlide,
) -> BoxFuture<'a, Result<Vec<Described>, Refusal>> {
    Box::pin(async move {
        adding(&a)?;
        Ok(Vec::from(titled(cx, &a.id).await?.1))
    })
}

pub fn add_slide<'a>(cx: &'a mut Cx<'_>, a: AddSlide) -> BoxFuture<'a, Result<Outcome, Refusal>> {
    Box::pin(async move {
        let new = adding(&a)?;
        let ids = client::fresh(&format!("{}\n{:?}\n{:?}", a.id, new.title, new.body));
        let mut requests = vec![client::create_slide(&ids, new.layout, new.at)];
        if let Some(t) = new.title {
            requests.push(client::insert_text(&ids.title, t));
        }
        if let Some(b) = new.body {
            requests.push(client::insert_text(&ids.body, b));
        }
        update(cx, &a.id, requests).await?;
        Ok(Outcome::result(json!({"added": a.id, "slide": ids.slide})))
    })
}

fn setting(a: &SetText) -> Result<(), Refusal> {
    id(&a.id)?;
    slide(&a.slide)?;
    if !client::valid_object(&a.shape) {
        return Err(Refusal::Invalid(BAD_BOX));
    }
    if !client::writable(&a.text, client::WRITE_CHARS) {
        return Err(Refusal::Invalid(BAD_TEXT));
    }
    Ok(())
}

pub fn check_set_text<'a>(_: &'a mut Cx<'_>, a: SetText) -> BoxFuture<'a, Result<(), Refusal>> {
    Box::pin(async move { setting(&a) })
}

/// The card names the presentation and shows what the box holds now;
/// it is drawn only for a box the slide has.
pub fn about_set_text<'a>(
    cx: &'a mut Cx<'_>,
    a: SetText,
) -> BoxFuture<'a, Result<Vec<Described>, Refusal>> {
    Box::pin(async move {
        setting(&a)?;
        let (_, [title, owner]) = titled(cx, &a.id).await?;
        let page = client::page(cx, &a.id, &a.slide).await?;
        let now = page.writable(&a.shape).ok_or(Refusal::Invalid(NO_BOX))?;
        Ok(vec![
            title,
            owner,
            Described {
                label: Words::new("There now"),
                value: or_empty(now.text().0),
                kind: Shows::Quote,
            },
        ])
    })
}

pub fn set_text<'a>(cx: &'a mut Cx<'_>, a: SetText) -> BoxFuture<'a, Result<Outcome, Refusal>> {
    Box::pin(async move {
        setting(&a)?;
        let page = client::page(cx, &a.id, &a.slide).await?;
        let now = page.writable(&a.shape).ok_or(Refusal::Invalid(NO_BOX))?;
        let mut requests = vec![];
        // Google refuses to delete from a box that holds nothing.
        if !now.raw.is_empty() {
            requests.push(client::delete_text(&a.shape));
        }
        if !a.text.is_empty() {
            requests.push(client::insert_text(&a.shape, &a.text));
        }
        if !requests.is_empty() {
            update(cx, &a.id, requests).await?;
        }
        Ok(Outcome::result(json!({"set": a.id, "box": a.shape})))
    })
}

fn replacing(a: &Replace) -> Result<Value, Refusal> {
    id(&a.id)?;
    let ok = !a.find.trim().is_empty()
        && client::writable(&a.find, client::FIND_CHARS)
        && client::writable(&a.with, client::WITH_CHARS);
    if !ok {
        return Err(Refusal::Invalid(BAD_FIND));
    }
    Ok(client::replace_all(
        &a.find,
        &a.with,
        a.match_case.unwrap_or(true),
    ))
}

pub fn check_replace_text<'a>(_: &'a mut Cx<'_>, a: Replace) -> BoxFuture<'a, Result<(), Refusal>> {
    Box::pin(async move { replacing(&a).map(|_| ()) })
}

pub fn about_replace_text<'a>(
    cx: &'a mut Cx<'_>,
    a: Replace,
) -> BoxFuture<'a, Result<Vec<Described>, Refusal>> {
    Box::pin(async move {
        replacing(&a)?;
        Ok(Vec::from(titled(cx, &a.id).await?.1))
    })
}

pub fn replace_text<'a>(cx: &'a mut Cx<'_>, a: Replace) -> BoxFuture<'a, Result<Outcome, Refusal>> {
    Box::pin(async move {
        let replies = update(cx, &a.id, vec![replacing(&a)?]).await?;
        let count = replies[0]["replaceAllText"]["occurrencesChanged"]
            .as_u64()
            .unwrap_or(0);
        Ok(Outcome::result(json!({"replaced": a.id, "count": count})))
    })
}

fn on_slide(id: &str, slide: &str) -> Result<(), Refusal> {
    self::id(id)?;
    self::slide(slide)
}

/// The rows a move's and a removal's card show: the presentation, and
/// the slide by its number and heading. Only for a slide that is there.
async fn slide_rows(cx: &Cx<'_>, id: &str, slide: &str) -> Result<Vec<Described>, Refusal> {
    let (deck, [title, owner]) = titled(cx, id).await?;
    let at = deck.place(slide).ok_or(Refusal::Invalid(NO_SLIDE))?;
    Ok(vec![
        title,
        owner,
        Described {
            label: Words::new("Slide"),
            value: deck.named(at),
            kind: Shows::Line,
        },
    ])
}

pub fn check_move_slide<'a>(_: &'a mut Cx<'_>, a: Move) -> BoxFuture<'a, Result<(), Refusal>> {
    Box::pin(async move { on_slide(&a.id, &a.slide) })
}

pub fn about_move_slide<'a>(
    cx: &'a mut Cx<'_>,
    a: Move,
) -> BoxFuture<'a, Result<Vec<Described>, Refusal>> {
    Box::pin(async move {
        on_slide(&a.id, &a.slide)?;
        slide_rows(cx, &a.id, &a.slide).await
    })
}

pub fn move_slide<'a>(cx: &'a mut Cx<'_>, a: Move) -> BoxFuture<'a, Result<Outcome, Refusal>> {
    Box::pin(async move {
        on_slide(&a.id, &a.slide)?;
        let deck = client::deck(cx, &a.id).await?;
        let from = deck.place(&a.slide).ok_or(Refusal::Invalid(NO_SLIDE))?;
        let to = (a.to as usize).min(deck.slides.len()) - 1;
        if to != from {
            // Google counts places as they are before the move.
            let index = if to < from { to } else { to + 1 };
            update(cx, &a.id, vec![client::move_slide(&a.slide, index)]).await?;
        }
        Ok(Outcome::result(
            json!({"moved": a.id, "slide": a.slide, "place": to + 1}),
        ))
    })
}

pub fn check_remove_slide<'a>(_: &'a mut Cx<'_>, a: OnSlide) -> BoxFuture<'a, Result<(), Refusal>> {
    Box::pin(async move { on_slide(&a.id, &a.slide) })
}

pub fn about_remove_slide<'a>(
    cx: &'a mut Cx<'_>,
    a: OnSlide,
) -> BoxFuture<'a, Result<Vec<Described>, Refusal>> {
    Box::pin(async move {
        on_slide(&a.id, &a.slide)?;
        let mut rows = slide_rows(cx, &a.id, &a.slide).await?;
        let page = client::page(cx, &a.id, &a.slide).await?;
        rows.push(Described {
            label: Words::new("On it"),
            value: or_empty(page.on_it()),
            kind: Shows::Quote,
        });
        Ok(rows)
    })
}

pub fn remove_slide<'a>(cx: &'a mut Cx<'_>, a: OnSlide) -> BoxFuture<'a, Result<Outcome, Refusal>> {
    Box::pin(async move {
        on_slide(&a.id, &a.slide)?;
        // Only a slide: the same request would remove any object.
        let deck = client::deck(cx, &a.id).await?;
        deck.place(&a.slide).ok_or(Refusal::Invalid(NO_SLIDE))?;
        update(cx, &a.id, vec![client::delete_object(&a.slide)]).await?;
        Ok(Outcome::result(json!({"removed": a.id, "slide": a.slide})))
    })
}
