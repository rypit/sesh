//! The one test path (specs/103 FR-005): every file of the corpus,
//! picture or document, takes the same steps, and each row of
//! `fixtures/files/corpus.toml` says what happens to it today. A new kind
//! of file is a new row, not new code here.
//!
//! The person's files are in the fake Open WebUI, reached through the
//! core's real seam; a row's `webui_text` stands for what Open WebUI
//! would take out of the file, and its `reading` for what the model reads
//! in a picture. Paperless is a stand-in that files whatever `docs` sends
//! it: what `docs` itself takes or refuses is what is tested.

use super::FILES;
use super::block;
use crate::core::kernel::{Authorised, Refused};
use crate::core::testing::corpus::{self, Differences, Row};
use crate::core::testing::fakes::{Asked, FakeService, says};
use crate::core::testing::world::{World, world_serving};
use crate::features::docs::DOCS;
use crate::features::library::LIBRARY;
use base64::Engine;
use serde_json::{Value, json};

static REG: &[&crate::core::declare::Feature] = &[&FILES, &LIBRARY, &DOCS];

const PAPERLESS_PW: &str = "paperless-admin-pw-for-the-test";

/// Paperless, standing in: a user for whoever is asked about, no tags,
/// and every file it is sent filed at once.
fn paperless(a: &Asked) -> (u16, Value) {
    let path: Vec<&str> = a.path.trim_matches('/').split('/').collect();
    match (a.method.as_str(), path.as_slice()) {
        ("GET", ["api", "users"]) => {
            let name = a.param("username__iexact").unwrap_or("");
            (200, json!({"results": [{"id": 2, "username": name}]}))
        }
        ("GET", ["api", "tags"]) => (200, json!({"results": []})),
        ("POST", ["api", "documents", "post_document"]) => (200, json!("task-1")),
        ("GET", ["api", "tasks"]) => (
            200,
            json!([{"task_id": "task-1", "status": "SUCCESS", "related_document": "501"}]),
        ),
        _ => (200, json!({})),
    }
}

async fn act(
    w: &World,
    who: &Authorised,
    feature: &str,
    action: &str,
    args: Value,
) -> Result<Value, Refused> {
    w.kernel
        .act(who, feature, action, args)
        .await
        .map(|o| o.result)
}

/// The needle that picks a row's reading out of a request: the end of
/// a picture's bytes as they are sent, or the start of a document's text.
fn needle(r: &Row, bytes: &[u8]) -> Option<String> {
    if r.reading.is_empty() {
        return None;
    }
    if r.kind.starts_with("image/") {
        let b64 = base64::engine::general_purpose::STANDARD.encode(bytes);
        return Some(b64[b64.len().saturating_sub(80)..].to_string());
    }
    let start: String = r
        .webui_text
        .chars()
        .take_while(|c| c.is_alphanumeric() || " ,.:'".contains(*c))
        .take(50)
        .collect();
    (!start.is_empty()).then_some(start)
}

/// FR-005, FR-006, FR-007.
#[tokio::test]
async fn every_file_in_the_corpus_takes_the_same_path() {
    let dir = corpus::dir();
    let rows = corpus::load(&dir).unwrap().file;
    let svc = FakeService::start(|a| {
        let (status, body) = paperless(a);
        (status, serde_json::to_vec(&body).unwrap())
    })
    .await;
    let url = svc.url.clone();
    let w = world_serving(
        REG,
        move |s| {
            s.outside.insert("paperless".into(), url);
            // Every row is written, made and handed over in one run.
            s.features
                .insert("files".into(), json!({"per_run": 100, "wait_secs": 0}));
        },
        &["sesh-vision"],
    )
    .await;
    w.store.set("DOCS__ADMIN_PASSWORD", PAPERLESS_PW);
    *w.router.chat.lock().unwrap() = says("DESCRIPTION: no reading was set for this request");
    let (ana, ben) = (w.agent("a1", 1), w.agent("b1", 1));
    let mut d = Differences::default();

    // 1. Each sent row arrives as Ana's upload; each made row is made.
    let mut ids: Vec<(Row, Option<String>)> = Vec::new();
    for r in &rows {
        let bytes = r.bytes(&dir);
        if let Some(n) = needle(r, &bytes) {
            w.router.chat_by.lock().unwrap().push((n, says(&r.reading)));
        }
        if let Some(m) = &r.make {
            let args: Value = serde_json::from_str(&m.args).unwrap();
            let made = act(&w, &ana, "files", &m.action, args).await;
            d.holds(&r.id, "made", "made", made.is_ok());
            let id = made.ok().and_then(|v| v["id"].as_str().map(String::from));
            ids.push((r.clone(), id));
        } else {
            w.webui
                .lock()
                .unwrap()
                .upload("ana", r.sent_as(), &r.kind, &bytes, &r.webui_text);
            ids.push((r.clone(), None));
        }
    }
    // Listing finds what arrived; then every file waiting is read.
    act(&w, &ana, "files", "list", json!({})).await.unwrap();
    while w.kernel.run_deferred().await.done > 0 {}
    let list = act(&w, &ana, "files", "list", json!({})).await.unwrap();
    let list = list.as_array().unwrap().clone();

    for (r, made) in &ids {
        // 2. Listed, its name cleaned, its kind and size as sent.
        let name = match made {
            Some(_) => None,
            None => Some(block::name(r.sent_as())),
        };
        let entry = list.iter().find(|f| match (made, &name) {
            (Some(id), _) => f["id"] == json!(id),
            (None, Some(n)) => f["name"] == json!(n) && f["kind"] == json!(r.kind),
            _ => false,
        });
        let Some(entry) = entry else {
            d.same(&r.id, "listed", "listed", "not listed");
            continue;
        };
        let id = entry["id"].as_str().unwrap().to_string();
        if made.is_none() {
            d.same(&r.id, "size", r.bytes(&dir).len(), &entry["size"]);
        }
        // 3. Read or not, and why.
        let state = match entry["read"].as_bool() {
            Some(true) => "read".to_string(),
            _ => entry["status"]
                .as_str()
                .unwrap_or("")
                .replacen("can't be read: ", "unread: ", 1),
        };
        d.same(&r.id, "read", &r.today.chat, &state);
        // 4. Its text holds the row's words.
        let read = act(&w, &ana, "files", "read", json!({"id": id}))
            .await
            .unwrap_or_default();
        let text = read["text"].as_str().unwrap_or("");
        for word in &r.today.words {
            d.holds(
                &r.id,
                "text",
                format!("holds {word:?}"),
                text.contains(word),
            );
        }
        // No step keeps a photo's metadata today: when it was taken and
        // where are in neither its entry nor its reading.
        if let Some(p) = &r.photo {
            let seen = format!("{entry}{read}");
            let date = p.taken.get(..10).unwrap_or(&p.taken);
            let mut kept = vec![date.to_string(), date.replace('-', ":")];
            kept.extend(p.lat.map(|l| format!("{l:.3}")));
            kept.extend(p.lon.map(|l| format!("{l:.3}")));
            kept.extend(p.zone.clone());
            for k in kept {
                d.holds(
                    &r.id,
                    "metadata",
                    format!("{k:?} not kept"),
                    !seen.contains(&k),
                );
            }
        }
        // 5. Found by its words or its name, within the file.
        let found = act(
            &w,
            &ana,
            "library",
            "search",
            json!({"query": r.today.found_by, "kind": "file", "in": id}),
        )
        .await
        .map(|v| {
            v["results"]
                .as_array()
                .is_some_and(|a| a.iter().any(|h| h["ref"] == json!(id)))
        })
        .unwrap_or(false);
        d.holds(
            &r.id,
            "found",
            format!("found by {:?}", r.today.found_by),
            found,
        );
        // 6. Ben's agent gets no file for its id.
        for action in ["read", "ref"] {
            let theirs = act(&w, &ben, "files", action, json!({"id": id})).await;
            d.same(
                &r.id,
                &format!("ben's {action}"),
                404,
                theirs.err().map_or(200, |e| e.status),
            );
        }
        // 7. Filed in docs, or refused, as docs takes its kind.
        let filed = match act(&w, &ana, "files", "ref", json!({"id": id})).await {
            Ok(v) => act(
                &w,
                &ana,
                "docs",
                "upload",
                json!({"ref": v["ref"], "title": "corpus"}),
            )
            .await
            .map(|v| v["status"].as_str().unwrap_or("").to_string()),
            Err(e) => Err(e),
        };
        let filed = match filed {
            Ok(s) => s,
            Err(e) if e.status == 400 => "refused".into(),
            Err(e) => format!("failed: {} {}", e.status, e.message),
        };
        d.same(&r.id, "docs", &r.today.docs, &filed);
        // 8. Handed over.
        let given = act(&w, &ana, "files", "give", json!({"id": id})).await;
        d.holds(&r.id, "give", "handed over", given.is_ok());
    }

    // 9. No file's name, words or text in the audit log.
    let audit = json!(w.db.audit_rows().await).to_string();
    for r in &rows {
        let mut secret: Vec<&str> = r.today.words.iter().map(String::as_str).collect();
        if !r.file.is_empty() {
            secret.push(r.sent_as());
        }
        for s in secret {
            d.holds(
                &r.id,
                "audit",
                format!("{s:?} not in the audit log"),
                !audit.contains(s),
            );
        }
    }
    d.finish();
}
