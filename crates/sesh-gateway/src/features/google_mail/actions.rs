//! google_mail's handlers: each checks its typed arguments, makes its
//! tool call through the seam and maps the result.
//!
//! - Every recipient of a send is in its arguments: on its card and in
//!   its standing rule's scope. Gmail's `reply` and `forward`, which
//!   choose recipients themselves, are never called.
//! - A file is attached only from the calling agent's own live
//!   reference, within the bound, and is read only when the call runs.
//! - A check reaches nothing outside: a check that met a missing grant
//!   would refuse where the person should be shown how to connect.

use super::client::{self, Place};
use crate::core::cx::{Cx, Outcome, Refusal};
use crate::core::data;
use crate::core::declare::{Described, Shows, Words};
use crate::core::input::NoArgs;
use crate::core::policy::address;
use futures_util::future::BoxFuture;
use schemars::JsonSchema;
use serde::Deserialize;
use serde_json::{Value, json};

/// The most recipients of one message, in to, cc and bcc together.
pub const RECIPIENTS_MAX: usize = 20;
/// The most files attached to one message.
pub const FILES_MAX: usize = 5;
/// The most bytes attached to one message, together.
pub const ATTACHED_MAX: u64 = 10 << 20;

/// Where `find` looks.
#[derive(Clone, Copy, Deserialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
pub enum In {
    Inbox,
    Sent,
    Anywhere,
}

/// `find`'s arguments.
#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Find {
    /// Words the mail holds.
    #[schemars(length(min = 1, max = 200))]
    pub words: Option<String>,
    /// Only mail from this address.
    #[schemars(length(min = 3, max = 254))]
    pub from: Option<String>,
    /// Only mail to this address.
    #[schemars(length(min = 3, max = 254))]
    pub to: Option<String>,
    /// Only mail after this day, `YYYY-MM-DD`.
    #[schemars(length(min = 1, max = 40))]
    pub after: Option<String>,
    /// Only mail before this day.
    #[schemars(length(min = 1, max = 40))]
    pub before: Option<String>,
    /// Only unread mail.
    pub unread: Option<bool>,
    /// Only mail with an attachment.
    pub attachment: Option<bool>,
    /// Where to look (anywhere if left out; never spam or trash).
    #[serde(rename = "in")]
    pub place: Option<In>,
    /// At most this many (10 if left out).
    #[schemars(range(min = 1, max = 20))]
    pub limit: Option<u64>,
    /// The `next` a call before gave.
    #[schemars(length(min = 1, max = 2000))]
    pub page: Option<String>,
}

/// One thread's arguments.
#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ById {
    #[schemars(length(min = 1, max = 100))]
    pub id: String,
}

/// A message to draft or to send.
#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Letter {
    /// Plain addresses, one each.
    #[schemars(length(max = 20), inner(length(min = 3, max = 254)))]
    pub to: Option<Vec<String>>,
    /// Copies to.
    #[schemars(length(max = 20), inner(length(min = 3, max = 254)))]
    pub cc: Option<Vec<String>>,
    /// Hidden copies to.
    #[schemars(length(max = 20), inner(length(min = 3, max = 254)))]
    pub bcc: Option<Vec<String>>,
    #[schemars(length(min = 1, max = 300))]
    pub subject: String,
    /// Plain text, no markup.
    #[schemars(length(min = 1, max = 50_000))]
    pub text: String,
    /// The id of the message it answers.
    #[schemars(length(min = 1, max = 100))]
    pub reply_to: Option<String>,
    /// File references to attach.
    #[schemars(length(max = 5), inner(length(min = 1, max = 64)))]
    pub files: Option<Vec<String>>,
}

/// `label`'s arguments.
#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Label {
    #[schemars(length(min = 1, max = 100))]
    pub id: String,
    /// A label's id, or `unread` or `starred`.
    #[schemars(length(min = 1, max = 100))]
    pub label: String,
    /// Take it off instead.
    pub remove: Option<bool>,
}

const BAD_ID: Words = Words::new("That is not a thread's id; google_mail.find gives the ids.");
const BAD_MESSAGE: Words =
    Words::new("That is not a message's id; google_mail.thread gives the ids.");
const BAD_PAGE: Words = Words::new("That is not a page google_mail.find gave.");
const BAD_ADDRESS: Words = Words::new(
    "Each recipient is one plain mail address, like name@example.org: no name, no list in one.",
);
const BAD_DAY: Words = Words::new("A day is written YYYY-MM-DD.");
const NOBODY: Words = Words::new("A message to send needs someone in to. Nothing was sent.");
const TOO_MANY: Words = Words::new("That is more recipients than one message may have.");
const NO_TEXT: Words = Words::new("There is no text in that; nothing was done.");
const UNKNOWN_REF: Words =
    Words::new("A file reference is unknown or has expired; nothing was done.");
const TOO_LARGE: Words =
    Words::new("Those files are more than 10 MB together, the most attached; nothing was done.");
const BAD_LABEL: Words = Words::new(
    "That is not one of the person's labels; google_mail.labels gives their ids. Nothing was \
done.",
);
const UNREADABLE: Words = Words::new("Gmail sent an answer that could not be read.");
const DRAFTS_FULL: Words = Words::new(
    "That is as many drafts as may be left in an hour without asking the person; nothing was \
drafted. Try again later.",
);

/// The bound's period: a plain draft counts for an hour (specs/082).
const HOUR: i64 = 3600;

fn id(s: &str, or: Words) -> Result<(), Refusal> {
    if client::valid_id(s) {
        Ok(())
    } else {
        Err(Refusal::Invalid(or))
    }
}

fn one_address(s: &str) -> Result<String, Refusal> {
    address(s).ok_or(Refusal::Invalid(BAD_ADDRESS))
}

fn one_day(s: &Option<String>) -> Result<Option<&str>, Refusal> {
    match s.as_deref() {
        Some(d) if client::day(d) => Ok(Some(d)),
        Some(_) => Err(Refusal::Invalid(BAD_DAY)),
        None => Ok(None),
    }
}

pub fn find<'a>(cx: &'a mut Cx<'_>, a: Find) -> BoxFuture<'a, Result<Outcome, Refusal>> {
    Box::pin(async move {
        if a.page.as_deref().is_some_and(|p| !client::page_token(p)) {
            return Err(Refusal::Invalid(BAD_PAGE));
        }
        let search = client::Search {
            words: a.words.as_deref(),
            from: a.from.as_deref().map(one_address).transpose()?,
            to: a.to.as_deref().map(one_address).transpose()?,
            after: one_day(&a.after)?,
            before: one_day(&a.before)?,
            unread: a.unread.unwrap_or(false),
            attachment: a.attachment.unwrap_or(false),
            place: a.place.map(|p| match p {
                In::Inbox => Place::Inbox,
                In::Sent => Place::Sent,
                In::Anywhere => Place::Anywhere,
            }),
        };
        let limit = a.limit.unwrap_or(10);
        let mut args = json!({"pageSize": limit, "view": "THREAD_VIEW_METADATA_ONLY"});
        let query = client::query(&search);
        if !query.is_empty() {
            args["query"] = json!(query);
        }
        if let Some(p) = a.page {
            args["pageToken"] = json!(p);
        }
        let r = client::call(cx, client::SEARCH_THREADS, args).await?;
        Ok(Outcome::result(client::threads(&r, limit as usize)))
    })
}

pub fn thread<'a>(cx: &'a mut Cx<'_>, a: ById) -> BoxFuture<'a, Result<Outcome, Refusal>> {
    Box::pin(async move {
        id(&a.id, BAD_ID)?;
        let r = client::call(
            cx,
            client::GET_THREAD,
            json!({"threadId": a.id, "messageFormat": "PLAIN_TEXT"}),
        )
        .await?;
        client::thread(&r)
            .map(Outcome::result)
            .ok_or(Refusal::Outside(UNREADABLE))
    })
}

pub fn labels<'a>(cx: &'a mut Cx<'_>, _: NoArgs) -> BoxFuture<'a, Result<Outcome, Refusal>> {
    Box::pin(async move {
        let r = client::call(cx, client::LIST_LABELS, json!({})).await?;
        let labels: Vec<Value> = client::labels(&r)
            .into_iter()
            .map(|(id, name)| json!({"id": id, "name": name}))
            .collect();
        Ok(Outcome::result(json!({"labels": labels})))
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

/// A letter's own arguments, checked: what the tool is sent but for its
/// files. `sending` needs someone in `to`.
fn letter(a: &Letter, sending: bool) -> Result<Value, Refusal> {
    let list = |v: &Option<Vec<String>>| -> Result<Vec<String>, Refusal> {
        v.iter().flatten().map(|s| one_address(s)).collect()
    };
    let (to, cc, bcc) = (list(&a.to)?, list(&a.cc)?, list(&a.bcc)?);
    if sending && to.is_empty() {
        return Err(Refusal::Invalid(NOBODY));
    }
    if to.len() + cc.len() + bcc.len() > RECIPIENTS_MAX {
        return Err(Refusal::Invalid(TOO_MANY));
    }
    if a.subject.trim().is_empty() || a.text.trim().is_empty() {
        return Err(Refusal::Invalid(NO_TEXT));
    }
    if a.files.iter().flatten().count() > FILES_MAX {
        return Err(Refusal::Invalid(TOO_LARGE));
    }
    let mut out = json!({"subject": a.subject.trim(), "body": a.text});
    for (k, v) in [("to", to), ("cc", cc), ("bcc", bcc)] {
        if !v.is_empty() {
            out[k] = json!(v);
        }
    }
    if let Some(m) = &a.reply_to {
        id(m, BAD_MESSAGE)?;
        out["replyToMessageId"] = json!(m);
    }
    Ok(out)
}

/// The files a letter names, by reference: each the calling agent's own
/// and live, and together within the bound. No byte is read.
async fn named_files(cx: &Cx<'_>, a: &Letter) -> Result<(), Refusal> {
    let mut total: u64 = 0;
    for r in a.files.iter().flatten() {
        let info = match cx.files.resolve(r).await {
            Ok(i) => i,
            Err(Refusal::NotFound) => return Err(Refusal::Invalid(UNKNOWN_REF)),
            Err(e) => return Err(e),
        };
        total = total.saturating_add(u64::try_from(info.size).unwrap_or(u64::MAX));
        if total > ATTACHED_MAX {
            return Err(Refusal::Invalid(TOO_LARGE));
        }
    }
    Ok(())
}

/// The letter's files as the tool takes them, read now.
async fn attachments(cx: &Cx<'_>, a: &Letter) -> Result<Vec<Value>, Refusal> {
    use base64::Engine;
    named_files(cx, a).await?;
    let mut out = vec![];
    let mut total: u64 = 0;
    for r in a.files.iter().flatten() {
        let info = cx.files.resolve(r).await?;
        let bytes = cx.files.bytes(r).await?;
        total = total.saturating_add(bytes.len() as u64);
        if total > ATTACHED_MAX {
            return Err(Refusal::Invalid(TOO_LARGE));
        }
        out.push(json!({
            "filename": info.name,
            "mimeType": info.mime,
            "content": base64::engine::general_purpose::STANDARD.encode(&bytes),
        }));
    }
    Ok(out)
}

/// The whole call for a letter: its arguments and its files.
async fn posted(cx: &Cx<'_>, a: &Letter, sending: bool) -> Result<Value, Refusal> {
    let mut args = letter(a, sending)?;
    let files = attachments(cx, a).await?;
    if !files.is_empty() {
        args["attachments"] = json!(files);
    }
    Ok(args)
}

/// A plain draft: no file, answering no message. It asks nobody
/// (`draft_asks`), so it is counted against the bound (specs/082 FR-004).
fn plain(a: &Letter) -> bool {
    a.files.iter().flatten().next().is_none() && a.reply_to.is_none()
}

/// Whether one more plain draft is within the bound of the last hour
/// (specs/082 FR-002). Calls made at the same moment may pass it by as
/// many as run at once: the row is written only after Gmail answers.
async fn room(cx: &Cx<'_>) -> Result<(), Refusal> {
    let row = cx
        .rows
        .query_one(
            "SELECT count(*) AS n FROM google_mail_drafts WHERE at > $1",
            &[&(cx.now - HOUR)],
        )
        .await?;
    let n: i64 = data::col(&row, "n")?;
    let most = i64::try_from(cx.settings.count(super::DRAFTS_PER_HOUR)).unwrap_or(i64::MAX);
    if n >= most {
        return Err(Refusal::Conflict(DRAFTS_FULL));
    }
    Ok(())
}

pub fn check_draft<'a>(cx: &'a mut Cx<'_>, a: Letter) -> BoxFuture<'a, Result<(), Refusal>> {
    Box::pin(async move {
        letter(&a, false)?;
        named_files(cx, &a).await?;
        if plain(&a) {
            room(cx).await?;
        }
        Ok(())
    })
}

pub fn draft<'a>(cx: &'a mut Cx<'_>, a: Letter) -> BoxFuture<'a, Result<Outcome, Refusal>> {
    Box::pin(async move {
        let counted = plain(&a);
        if counted {
            room(cx).await?;
        }
        let args = posted(cx, &a, false).await?;
        let r = client::call(cx, client::CREATE_DRAFT, args).await?;
        let made = client::made(&r).ok_or(Refusal::Outside(UNREADABLE))?;
        if counted {
            // Written after Gmail's answer: a handler holds no changed row
            // across an outside call (contract §4).
            cx.rows
                .execute(
                    "DELETE FROM google_mail_drafts WHERE at <= $1",
                    &[&(cx.now - HOUR)],
                )
                .await?;
            cx.rows
                .execute(
                    "INSERT INTO google_mail_drafts (at) VALUES ($1)",
                    &[&cx.now],
                )
                .await?;
        }
        Ok(Outcome::result(json!({ "drafted": made })).made_id(&made))
    })
}

pub fn check_send<'a>(cx: &'a mut Cx<'_>, a: Letter) -> BoxFuture<'a, Result<(), Refusal>> {
    Box::pin(async move {
        letter(&a, true)?;
        named_files(cx, &a).await
    })
}

pub fn send<'a>(cx: &'a mut Cx<'_>, a: Letter) -> BoxFuture<'a, Result<Outcome, Refusal>> {
    Box::pin(async move {
        let args = posted(cx, &a, true).await?;
        let r = client::call(cx, client::SEND_MESSAGE, args).await?;
        let made = client::made(&r).ok_or(Refusal::Outside(UNREADABLE))?;
        Ok(Outcome::result(json!({ "sent": made })).made_id(&made))
    })
}

fn described(label: &'static str, value: Option<String>) -> Described {
    Described {
        label: Words::new(label),
        value: value.unwrap_or_default(),
        kind: Shows::Line,
    }
}

/// What a send answers, as Gmail names it: read as the person when
/// their card is drawn. Nothing for a message that answers none.
pub fn about_send<'a>(
    cx: &'a mut Cx<'_>,
    a: Letter,
) -> BoxFuture<'a, Result<Vec<Described>, Refusal>> {
    Box::pin(async move {
        let Some(m) = a.reply_to else {
            return Ok(vec![]);
        };
        id(&m, BAD_MESSAGE)?;
        let r = client::call(
            cx,
            client::GET_MESSAGE,
            json!({"messageId": m, "messageFormat": "METADATA_ONLY"}),
        )
        .await?;
        let wrapped = json!({"messages": [r]});
        let (subject, from, _) = client::named(&wrapped);
        Ok(vec![
            described("In answer to", subject),
            described("Which is from", from),
        ])
    })
}

/// The thread a tidying ask is about, as Gmail names it.
async fn about_thread(cx: &Cx<'_>, thread: &str) -> Result<Vec<Described>, Refusal> {
    id(thread, BAD_ID)?;
    let r = client::call(
        cx,
        client::GET_THREAD,
        json!({"threadId": thread, "messageFormat": "METADATA_ONLY"}),
    )
    .await?;
    let (subject, from, count) = client::named(&r);
    Ok(vec![
        described("Subject", subject),
        described("From", from),
        described("Messages", Some(count.to_string())),
    ])
}

pub fn about_one<'a>(
    cx: &'a mut Cx<'_>,
    a: ById,
) -> BoxFuture<'a, Result<Vec<Described>, Refusal>> {
    Box::pin(async move { about_thread(cx, &a.id).await })
}

/// The label a call names, as the tool takes it: `UNREAD`, `STARRED`,
/// or an id shaped like one (whose it is the handler asks Gmail).
fn label_id(label: &str) -> Result<(String, bool), Refusal> {
    match label {
        "unread" => Ok(("UNREAD".into(), true)),
        "starred" => Ok(("STARRED".into(), true)),
        l if client::valid_id(l) => Ok((l.to_string(), false)),
        _ => Err(Refusal::Invalid(BAD_LABEL)),
    }
}

/// The person's own label with this id: its name.
async fn own_label(cx: &Cx<'_>, label: &str) -> Result<String, Refusal> {
    let r = client::call(cx, client::LIST_LABELS, json!({})).await?;
    client::labels(&r)
        .into_iter()
        .find(|(id, _)| id == label)
        .map(|(_, name)| name)
        .ok_or(Refusal::Invalid(BAD_LABEL))
}

pub fn about_label<'a>(
    cx: &'a mut Cx<'_>,
    a: Label,
) -> BoxFuture<'a, Result<Vec<Described>, Refusal>> {
    Box::pin(async move {
        let mut out = about_thread(cx, &a.id).await?;
        let (label, fixed) = label_id(&a.label)?;
        let name = if fixed {
            a.label.clone()
        } else {
            own_label(cx, &label).await?
        };
        out.push(described("Label", Some(name)));
        Ok(out)
    })
}

pub fn check_one<'a>(_: &'a mut Cx<'_>, a: ById) -> BoxFuture<'a, Result<(), Refusal>> {
    Box::pin(async move { id(&a.id, BAD_ID) })
}

pub fn check_label<'a>(_: &'a mut Cx<'_>, a: Label) -> BoxFuture<'a, Result<(), Refusal>> {
    Box::pin(async move {
        id(&a.id, BAD_ID)?;
        label_id(&a.label).map(|_| ())
    })
}

pub fn archive<'a>(cx: &'a mut Cx<'_>, a: ById) -> BoxFuture<'a, Result<Outcome, Refusal>> {
    Box::pin(async move {
        id(&a.id, BAD_ID)?;
        client::call(
            cx,
            client::UNLABEL_THREAD,
            json!({"threadId": a.id, "labelIds": ["INBOX"]}),
        )
        .await?;
        Ok(Outcome::result(json!({"archived": a.id})))
    })
}

pub fn label<'a>(cx: &'a mut Cx<'_>, a: Label) -> BoxFuture<'a, Result<Outcome, Refusal>> {
    Box::pin(async move {
        id(&a.id, BAD_ID)?;
        let (label, fixed) = label_id(&a.label)?;
        if !fixed {
            own_label(cx, &label).await?;
        }
        let remove = a.remove.unwrap_or(false);
        let tool = if remove {
            client::UNLABEL_THREAD
        } else {
            client::LABEL_THREAD
        };
        client::call(cx, tool, json!({"threadId": a.id, "labelIds": [label]})).await?;
        let word = if remove { "unlabelled" } else { "labelled" };
        Ok(Outcome::result(json!({word: a.id, "label": a.label})))
    })
}

pub fn trash<'a>(cx: &'a mut Cx<'_>, a: ById) -> BoxFuture<'a, Result<Outcome, Refusal>> {
    Box::pin(async move {
        id(&a.id, BAD_ID)?;
        client::call(cx, client::TRASH_THREAD, json!({"threadId": a.id})).await?;
        Ok(Outcome::result(json!({"trashed": a.id})))
    })
}
