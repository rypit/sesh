//! docs' seam (constitution VIII; ADR 0043 d9; ADR 0008): the one module
//! that reaches Paperless-ngx, through the core's `cx.outside` only.
//!
//! - It signs in as Paperless's admin (`sesh-gateway`, whose password
//!   `sesh up` gives as the install's credential) and enforces owners
//!   itself: one Paperless user per person, `sesh-<owner>`, matched by
//!   exact name or made (no one signs in as it); every search and read is
//!   filtered again by that user's id, so another person's document
//!   reads exactly as one that isn't there (L-ISO-060).
//! - A file is handed to Paperless as the admin, which keeps it
//!   (invisible to every person) until it is read; then it is given its
//!   owner. A finished upload that names no document is looked for only
//!   among the admin's own, by title and file name together (L-ISO-062).
//! - A document's file goes only to an owner who may read it, checked
//!   again when its bytes are asked for (L-ISO-061).

use crate::core::cx::{Cx, Refusal};
use crate::core::declare::{Hosts, Outside, Words};
use crate::core::outside::{Method, Part, Reply, Req};
use crate::core::seams::secrets::SecretValue;
use serde_json::{Value, json};
use std::time::Duration;

/// Paperless-ngx, on the gateway's `docs` network unless the operator
/// puts it elsewhere. A document's JSON carries its text, and its
/// original is read whole: 16 MiB at most.
pub const PAPERLESS: Outside = Outside {
    component: "paperless",
    hosts: Hosts::At("http://paperless:8000"),
    reply_max: 16 << 20,
    secs: 30,
    gap_ms: 0,
};

/// The install's credential: the password of Paperless's admin account.
pub const ADMIN_PASSWORD: &str = "ADMIN_PASSWORD";
/// Paperless's admin account, which `sesh up` makes for the gateway.
pub const ADMIN: &str = "sesh-gateway";

/// The most of a document's text an agent gets.
pub const CONTENT_CAP: usize = 20_000;

/// PDF and images only: Office files need Tika and Gotenberg, which sesh
/// doesn't run.
pub const UPLOAD_TYPES: [&str; 4] = ["application/pdf", "image/png", "image/jpeg", "image/tiff"];

/// How long between two looks at a file being read, and how many looks
/// an upload waits inline, and a deferred try makes.
const POLL: Duration = Duration::from_millis(if cfg!(test) { 5 } else { 500 });
pub const INLINE_POLLS: u32 = 40;
pub const DEFERRED_POLLS: u32 = 20;

const NOT_SET_UP: Words = Words::new(
    "The document service isn't set up: its admin password is not set. Nothing was done.",
);
pub const UNAVAILABLE: Words =
    Words::new("The document service is unavailable or answered with an error; nothing was done.");
const ADMIN_REFUSED: Words =
    Words::new("The document service refused the gateway's admin account; nothing was done.");
const NOT_THEIRS: Words =
    Words::new("The document service's account for this person is not one sesh may use.");
const REFUSED_FILE: Words = Words::new("The document service refused the file; nothing was filed.");
const COULDNT_READ: Words =
    Words::new("The document service couldn't read the file; nothing was filed.");

/// The admin's login, for this call.
pub struct Admin(SecretValue);

/// The admin's login: the install's credential.
pub async fn admin(cx: &Cx<'_>) -> Result<Admin, Refusal> {
    let pw = cx.secrets.get(ADMIN_PASSWORD).await?;
    match pw.filter(|v| !v.expose().is_empty()) {
        Some(pw) => Ok(Admin(pw)),
        None => Err(Refusal::Unavailable(NOT_SET_UP)),
    }
}

async fn send(
    cx: &Cx<'_>,
    a: &Admin,
    method: Method,
    path: &str,
    query: &[(&str, &str)],
    json: Option<&Value>,
    form: Option<&[Part<'_>]>,
) -> Result<Reply, Refusal> {
    let r = cx
        .outside
        .call(
            PAPERLESS.component,
            path,
            query,
            Req {
                method: Some(method),
                json,
                form,
                basic: Some((ADMIN, &a.0)),
                ..Req::default()
            },
        )
        .await?;
    match r.status {
        401 | 403 => Err(Refusal::Outside(ADMIN_REFUSED)),
        _ => Ok(r),
    }
}

/// A GET's JSON: a missing thing is `NotFound`, any other failure the
/// service's.
async fn get(cx: &Cx<'_>, a: &Admin, path: &str, query: &[(&str, &str)]) -> Result<Value, Refusal> {
    let r = send(cx, a, Method::Get, path, query, None, None).await?;
    match r.status {
        404 => Err(Refusal::NotFound),
        _ if !r.success() => Err(Refusal::Outside(UNAVAILABLE)),
        _ => r.json().ok_or(Refusal::Outside(UNAVAILABLE)),
    }
}

/// A write's JSON reply.
async fn write(
    cx: &Cx<'_>,
    a: &Admin,
    method: Method,
    path: &str,
    body: &Value,
) -> Result<Value, Refusal> {
    let r = send(cx, a, method, path, &[], Some(body), None).await?;
    if !r.success() {
        return Err(Refusal::Outside(UNAVAILABLE));
    }
    Ok(r.json().unwrap_or(Value::Null))
}

fn results(v: &Value) -> impl Iterator<Item = &Value> {
    v["results"].as_array().into_iter().flatten()
}

/// `sesh secret rotate` (L-OPS-013): Paperless's admin account, found
/// by its exact name as the admin with the current password, given the
/// new one. Install-wide.
pub fn rotate<'a>(
    cx: &'a mut Cx<'_>,
    new: SecretValue,
) -> futures_util::future::BoxFuture<'a, Result<(), Refusal>> {
    Box::pin(async move {
        let a = admin(cx).await?;
        let Some(id) = find_user(cx, &a, ADMIN).await? else {
            return Err(Refusal::Outside(ADMIN_REFUSED));
        };
        write(
            cx,
            &a,
            Method::Patch,
            &format!("/api/users/{id}/"),
            &json!({"password": new.expose()}),
        )
        .await
        .map(|_| ())
    })
}

/// A Paperless user's id, by exact name (a filter Paperless ignored would
/// otherwise hand back the first user).
async fn find_user(cx: &Cx<'_>, a: &Admin, name: &str) -> Result<Option<u64>, Refusal> {
    let found = get(cx, a, "/api/users/", &[("username__iexact", name)]).await?;
    Ok(results(&found)
        .find(|u| {
            u["username"]
                .as_str()
                .is_some_and(|n| n.eq_ignore_ascii_case(name))
        })
        .and_then(|u| u["id"].as_u64()))
}

/// The person's own Paperless user's id, made the first time: an account
/// nobody signs in to, with a long random password nobody keeps.
pub async fn owner_id(cx: &Cx<'_>, a: &Admin) -> Result<u64, Refusal> {
    let name = format!("sesh-{}", cx.owner.as_str());
    if name.eq_ignore_ascii_case(ADMIN) {
        return Err(Refusal::Outside(NOT_THEIRS));
    }
    if let Some(id) = find_user(cx, a, &name).await? {
        return Ok(id);
    }
    let pw = sesh_core::util::random_hex(32).map_err(|_| Refusal::Outside(UNAVAILABLE))?;
    let made = write(
        cx,
        a,
        Method::Post,
        "/api/users/",
        &json!({"username": name, "password": pw, "is_active": true}),
    )
    .await?;
    made["id"].as_u64().ok_or(Refusal::Outside(UNAVAILABLE))
}

/// Document `id`, if it is the owner's; anyone else's reads as none.
pub async fn readable(cx: &Cx<'_>, a: &Admin, owner: u64, id: u64) -> Result<Value, Refusal> {
    let d = get(cx, a, &format!("/api/documents/{id}/"), &[]).await?;
    if d["owner"].as_u64() != Some(owner) {
        return Err(Refusal::NotFound);
    }
    Ok(d)
}

fn cut(s: &str, n: usize) -> String {
    sesh_core::util::truncate(s, n, "… [cut]")
}

/// What a search shows of a document.
fn listed(d: &Value) -> Value {
    json!({"id": d["id"], "title": cut(d["title"].as_str().unwrap_or(""), 300),
        "created": d["created"], "tags": d["tags"]})
}

/// The owner's documents matching `query`: full text first, then (for a
/// document read moments ago, not yet indexed) title and content;
/// filtered again here.
pub async fn search(
    cx: &Cx<'_>,
    a: &Admin,
    owner: u64,
    query: &str,
    limit: u64,
) -> Result<Value, Refusal> {
    let (ids, size) = (owner.to_string(), limit.to_string());
    let mut v = Value::Null;
    for key in ["query", "title_content"] {
        v = get(
            cx,
            a,
            "/api/documents/",
            &[(key, query), ("owner__id__in", &ids), ("page_size", &size)],
        )
        .await?;
        if results(&v).next().is_some() {
            break;
        }
    }
    Ok(json!(
        results(&v)
            .filter(|d| d["owner"].as_u64() == Some(owner))
            .take(limit as usize)
            .map(listed)
            .collect::<Vec<_>>()
    ))
}

/// One document's text, cut to size.
pub fn document(d: &Value) -> Value {
    json!({"id": d["id"], "title": cut(d["title"].as_str().unwrap_or(""), 300),
        "tags": d["tags"], "created": d["created"],
        "content": cut(d["content"].as_str().unwrap_or(""), CONTENT_CAP)})
}

/// The ids of these tags of the owner's, made (as theirs) where they have
/// none of the name. Another person's tag of the same name is never
/// taken (threat model F28): the lookup names the owner, and each answer
/// is checked to be theirs.
pub async fn tag_ids(
    cx: &Cx<'_>,
    a: &Admin,
    owner: u64,
    tags: &[String],
) -> Result<Vec<u64>, Refusal> {
    let mut ids = vec![];
    let whose = owner.to_string();
    for t in tags {
        let found = get(
            cx,
            a,
            "/api/tags/",
            &[("name__iexact", t), ("owner__id", &whose)],
        )
        .await?;
        let exact = results(&found)
            .find(|x| {
                x["owner"].as_u64() == Some(owner)
                    && x["name"]
                        .as_str()
                        .is_some_and(|n| n.eq_ignore_ascii_case(t))
            })
            .and_then(|x| x["id"].as_u64());
        let id = match exact {
            Some(id) => id,
            None => write(
                cx,
                a,
                Method::Post,
                "/api/tags/",
                &json!({"name": t, "owner": owner}),
            )
            .await?["id"]
                .as_u64()
                .ok_or(Refusal::Outside(UNAVAILABLE))?,
        };
        ids.push(id);
    }
    Ok(ids)
}

/// A document's original file.
pub async fn original(cx: &Cx<'_>, a: &Admin, id: u64) -> Result<Vec<u8>, Refusal> {
    let r = send(
        cx,
        a,
        Method::Get,
        &format!("/api/documents/{id}/download/"),
        &[("original", "true")],
        None,
        None,
    )
    .await?;
    match r.status {
        404 => Err(Refusal::NotFound),
        _ if !r.success() => Err(Refusal::Outside(UNAVAILABLE)),
        _ => Ok(r.body),
    }
}

/// A file being read by Paperless.
pub struct Pending {
    pub task: String,
    pub title: String,
    pub filename: String,
}

/// Hands a file to Paperless (it is the admin's until it is read): its
/// reading task's id.
pub async fn upload(
    cx: &Cx<'_>,
    a: &Admin,
    file: (&str, &str, &[u8]),
    title: &str,
    tags: &[u64],
) -> Result<String, Refusal> {
    let (filename, mime, bytes) = file;
    let tags: Vec<String> = tags.iter().map(u64::to_string).collect();
    let mut parts = vec![
        Part::File {
            field: "document",
            name: filename,
            mime,
            bytes,
        },
        Part::Text("title", title),
    ];
    parts.extend(tags.iter().map(|t| Part::Text("tags", t)));
    let r = send(
        cx,
        a,
        Method::Post,
        "/api/documents/post_document/",
        &[],
        None,
        Some(&parts),
    )
    .await?;
    if !r.success() {
        return Err(Refusal::Outside(REFUSED_FILE));
    }
    let v = r.json().unwrap_or(Value::Null);
    v.as_str()
        .or(v["task_id"].as_str())
        .map(str::to_string)
        .ok_or(Refusal::Outside(UNAVAILABLE))
}

/// Paperless couldn't read a file.
pub fn unreadable() -> Refusal {
    Refusal::Outside(COULDNT_READ)
}

/// Where Paperless is with a task.
#[derive(Debug, PartialEq)]
pub enum TaskState {
    Waiting,
    Done(u64),
    /// Succeeded without naming the document.
    Finished,
    Failed,
}

/// Reads Paperless's task list for `task`. Versions differ: the list may
/// be bare or paged, the status upper or lower case, and the new document
/// in `related_document` or only in `result` (`{'document_id': 1}`, or
/// "... New document id 1 created"). An entry for another task is
/// ignored.
pub fn task_state(list: &Value, task: &str) -> TaskState {
    let items = list
        .as_array()
        .or(list["results"].as_array())
        .cloned()
        .unwrap_or_default();
    let Some(t) = items
        .iter()
        .find(|t| t["task_id"].as_str() == Some(task))
        .or(if items.len() == 1 && items[0]["task_id"].is_null() {
            items.first()
        } else {
            None
        })
    else {
        return TaskState::Waiting;
    };
    let digits_after = |s: &str, key: &str| -> Option<u64> {
        let at = s.find(key)? + key.len();
        let rest: String = s[at..]
            .chars()
            .skip_while(|c| !c.is_ascii_digit())
            .take_while(|c| c.is_ascii_digit())
            .collect();
        rest.parse().ok()
    };
    let result = match &t["result"] {
        Value::String(x) => x.clone(),
        Value::Null => String::new(),
        other => other.to_string(),
    };
    match t["status"]
        .as_str()
        .unwrap_or("")
        .to_ascii_uppercase()
        .as_str()
    {
        "SUCCESS" => t["related_document"]
            .as_u64()
            .or(t["related_document"].as_str().and_then(|x| x.parse().ok()))
            .or(t["result"]["document_id"].as_u64())
            .or(digits_after(&result, "document_id"))
            .or(digits_after(&result, "document id"))
            .map_or(TaskState::Finished, TaskState::Done),
        "FAILURE" | "REVOKED" => TaskState::Failed,
        _ => TaskState::Waiting,
    }
}

/// The one document still the admin's (so not yet given to anyone) with
/// this upload's exact title and file name. Only an unassigned upload can
/// match, never someone's document; and with more than one match none is
/// taken (specs/081 FR-006): another person's upload of the same name may
/// be among them, so this one waits until it can be told apart.
pub async fn find_unassigned(cx: &Cx<'_>, a: &Admin, up: &Pending) -> Result<Option<u64>, Refusal> {
    let Some(me) = find_user(cx, a, ADMIN).await? else {
        return Ok(None);
    };
    let me_s = me.to_string();
    let v = get(
        cx,
        a,
        "/api/documents/",
        &[
            ("title__iexact", &up.title),
            ("owner__id", &me_s),
            ("ordering", "-added"),
            ("page_size", "10"),
        ],
    )
    .await?;
    let matches: Vec<u64> = results(&v)
        .filter(|d| {
            d["owner"].as_u64() == Some(me)
                && d["title"].as_str() == Some(up.title.as_str())
                && d["original_file_name"]
                    .as_str()
                    .is_none_or(|f| f == up.filename)
        })
        .filter_map(|d| d["id"].as_u64())
        .collect();
    match matches.as_slice() {
        [one] => Ok(Some(*one)),
        [] => Ok(None),
        _ => {
            tracing::warn!(
                "an upload's document can't be told from another's of the same name; it waits unassigned"
            );
            Ok(None)
        }
    }
}

/// Where an upload is.
#[derive(Debug, PartialEq)]
pub enum Filed {
    /// Read, and given its owner: the document's id.
    Done(u64),
    /// Still being read.
    Reading,
    /// Paperless couldn't read it: there is no document.
    Unreadable,
}

/// Looks at most `polls` times for the file to have been read; once it
/// is, gives the document its owner.
pub async fn finish(
    cx: &Cx<'_>,
    a: &Admin,
    up: &Pending,
    owner: u64,
    polls: u32,
) -> Result<Filed, Refusal> {
    let mut finished = 0;
    for _ in 0..polls {
        let t = get(cx, a, "/api/tasks/", &[("task_id", &up.task)]).await?;
        let doc = match task_state(&t, &up.task) {
            TaskState::Done(id) => Some(id),
            TaskState::Failed => return Ok(Filed::Unreadable),
            // Done, but this Paperless didn't say which document: allow a
            // moment (the result can land just after the status), then
            // find it by its title and file name.
            TaskState::Finished => {
                finished += 1;
                if finished >= 4 {
                    find_unassigned(cx, a, up).await?
                } else {
                    None
                }
            }
            TaskState::Waiting => None,
        };
        if let Some(id) = doc {
            write(
                cx,
                a,
                Method::Patch,
                &format!("/api/documents/{id}/"),
                &json!({"owner": owner}),
            )
            .await?;
            return Ok(Filed::Done(id));
        }
        tokio::time::sleep(POLL).await;
    }
    Ok(Filed::Reading)
}
