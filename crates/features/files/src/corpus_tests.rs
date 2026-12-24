//! The one test path (specs/103 FR-005; specs/106 FR-014): every file of
//! the corpus, picture or document, takes the same steps through sesh's
//! one path for files, and each row of `fixtures/files/corpus.toml` says
//! what happens to it. A new kind of file is a new row, not new code here.
//!
//! The person's files arrive in the fake Open WebUI, reached through the
//! core's real seam, and are copied into sesh's own store; a row's
//! `converter` is what the fake converter answers for its bytes (the real
//! converter runs over the same files in `household_stack`), and its
//! `reading` what the model reads in its picture.

use super::FILES;
use super::block;
use base64::Engine;
use serde_json::{Value, json};
use sesh_feature_library::LIBRARY;
use sesh_gateway_core::kernel::{Authorised, Refused};
use sesh_gateway_core::testing::corpus::{self, Differences, Row};
use sesh_gateway_core::testing::fakes::{TINY_JPEG, says};
use sesh_gateway_core::testing::world::{World, world_serving};

static REG: &[&sesh_gateway_core::declare::Feature] = &[&FILES, &LIBRARY];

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

/// A JPEG of the row's own: the converter hands each picture's to the
/// model, so the fake model can tell them apart.
fn jpeg(r: &Row) -> Vec<u8> {
    let mut b = TINY_JPEG.to_vec();
    b.extend_from_slice(r.id.as_bytes());
    b
}

/// What the fake converter answers for a row, as JSON: its `converter`
/// table, with a picture's own JPEG.
fn answer(r: &Row) -> Option<Value> {
    let t = r.converter.as_ref()?;
    let mut v: Value = serde_json::to_value(t).ok()?;
    if v["is"] == "picture" {
        v["image"] = json!(base64::engine::general_purpose::STANDARD.encode(jpeg(r)));
    }
    Some(v)
}

/// The needle that picks a row's reading out of a request to the model:
/// the end of its picture as it is sent, or the start of its text.
fn needle(r: &Row) -> Option<String> {
    if r.reading.is_empty() {
        return None;
    }
    let v = answer(r);
    if v.as_ref().is_some_and(|v| v["is"] == "picture") {
        let b64 = base64::engine::general_purpose::STANDARD.encode(jpeg(r));
        return Some(b64[b64.len().saturating_sub(24)..].to_string());
    }
    let text = v
        .as_ref()
        .and_then(|v| v["text"].as_str().map(str::to_string))
        .unwrap_or_default();
    let start: String = text
        .chars()
        .take_while(|c| c.is_alphanumeric() || " ,.:'".contains(*c))
        .take(50)
        .collect();
    (!start.is_empty()).then_some(start)
}

/// The bytes sesh keeps for file `id`.
async fn kept(w: &World, id: &str) -> Option<Vec<u8>> {
    w.kept_bytes(id).await
}

/// FR-005, FR-006, FR-007 (specs/103); FR-001, FR-002, FR-004, FR-006 to
/// FR-010, FR-012 to FR-014 (specs/106).
#[tokio::test]
async fn every_file_in_the_corpus_takes_the_same_path() {
    let dir = corpus::dir();
    let rows = corpus::load(&dir).unwrap().file;
    let w = world_serving(
        REG,
        |s| {
            // Every row is written, made, kept and handed over in one run.
            s.features
                .insert("files".into(), json!({"per_run": 100, "wait_secs": 0}));
        },
        &["sesh-vision"],
    )
    .await;
    *w.router.chat.lock().unwrap() = says("DESCRIPTION: no reading was set for this request");
    let (ana, ben) = (w.agent("a1", 1), w.agent("b1", 1));
    let mut d = Differences::default();

    // 1. Each sent row arrives as Ana's upload; each made row is made.
    let mut ids: Vec<(Row, Option<String>)> = Vec::new();
    for r in &rows {
        let bytes = r.bytes(&dir);
        if let Some(n) = needle(r) {
            w.router.chat_by.lock().unwrap().push((n, says(&r.reading)));
        }
        if let Some(m) = &r.make {
            let args: Value = serde_json::from_str(&m.args).unwrap();
            let made = act(&w, &ana, "files", &m.action, args).await;
            d.holds(&r.id, "made", "made", made.is_ok());
            let id = made.ok().and_then(|v| v["id"].as_str().map(String::from));
            // What the gateway made is read back like any file: the
            // converter answers for its bytes.
            if let (Some(id), Some(v)) = (&id, answer(r))
                && let Some(b) = kept(&w, id).await
            {
                w.converter.answer_as(&b, &r.kind, v);
            }
            ids.push((r.clone(), id));
        } else {
            if let Some(v) = answer(r) {
                w.converter.answer_as(&bytes, &r.kind, v);
            }
            w.webui
                .lock()
                .unwrap()
                .upload("ana", r.sent_as(), &r.kind, &bytes, "");
            ids.push((r.clone(), None));
        }
    }
    // Listing finds what arrived; then every file is copied in and read.
    act(&w, &ana, "files", "list", json!({})).await.unwrap();
    while w.kernel.run_deferred().await.done > 0 {}
    let list = act(&w, &ana, "files", "list", json!({})).await.unwrap();
    let list = list.as_array().unwrap().clone();

    for (r, made) in &ids {
        // 2. Listed, its name cleaned, its kind and size as sent, and its
        // bytes in sesh's own store.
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
            let bytes = r.bytes(&dir);
            d.same(&r.id, "size", bytes.len(), &entry["size"]);
            d.holds(
                &r.id,
                "kept by sesh",
                "its bytes in sesh's store",
                kept(&w, &id).await == Some(bytes),
            );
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
        // A photo's time and zone are shown; its place never is.
        if let Some(p) = &r.photo {
            let seen = format!("{entry}{read}");
            let when = match &p.zone {
                Some(z) => format!("{}{z}", p.taken),
                None => format!("{} (local time, no zone)", p.taken),
            };
            d.holds(
                &r.id,
                "taken",
                format!("shows {when:?}"),
                seen.contains(&when),
            );
            let mut never: Vec<String> = vec![];
            never.extend(p.lat.map(|l| format!("{l:.3}")));
            never.extend(p.lon.map(|l| format!("{l:.3}")));
            for k in never {
                d.holds(
                    &r.id,
                    "place",
                    format!("{k:?} not shown"),
                    !seen.contains(&k),
                );
            }
        }
        // 5. Found by its words or its name, within the file: an answer
        // for it matched by `words` or `phrase`, never by meaning alone,
        // as the stack tier counts it (specs/115 FR-003).
        let found = act(
            &w,
            &ana,
            "library",
            "search",
            json!({"query": r.today.found_by, "kind": "file", "in": id}),
        )
        .await
        .map(|v| {
            v["results"].as_array().is_some_and(|a| {
                a.iter().any(|h| {
                    h["ref"] == json!(id)
                        && h["matched"]
                            .as_array()
                            .is_some_and(|ways| ways.iter().any(|w| w == "words" || w == "phrase"))
                })
            })
        })
        .unwrap_or(false);
        d.holds(
            &r.id,
            "found",
            format!("found by {:?}", r.today.found_by),
            found,
        );
        // 6. Ben's agent gets no file for its id.
        for action in ["read", "ref", "keep"] {
            let theirs = act(&w, &ben, "files", action, json!({"id": id})).await;
            d.same(
                &r.id,
                &format!("ben's {action}"),
                404,
                theirs.err().map_or(200, |e| e.status),
            );
        }
        // 7. Kept, with a title: found by it.
        let kept_ok = act(
            &w,
            &ana,
            "files",
            "keep",
            json!({"id": id, "title": format!("Corpus {}", r.id)}),
        )
        .await
        .is_ok_and(|v| v["kept"] == true);
        d.holds(&r.id, "kept", "kept", kept_ok);
        // 8. Handed over.
        let given = act(&w, &ana, "files", "give", json!({"id": id})).await;
        d.holds(&r.id, "give", "handed over", given.is_ok());
    }

    // 9. No file's name, words or text in the audit log, and the chat
    // app was never asked for a file's text.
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
    let asked_text = w
        .webui
        .lock()
        .unwrap()
        .file_calls
        .iter()
        .any(|(c, _)| c.contains("data/content"));
    d.holds("(all)", "text asked", "never", !asked_text);
    d.finish();
}
