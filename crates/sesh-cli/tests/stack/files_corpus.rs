//! The file corpus on the real services (specs/103 FR-008, specs/106): every
//! file of `fixtures/files/` sent to the real Open WebUI as a person's
//! upload, copied into sesh's own store and read by the real converter
//! (its OCR, its PDF batches, its photo facts), then found by its words.
//! A row's `real` in `corpus.toml` says what these gave; a row without one
//! is printed, so a first run (or one with `SESH_CORPUS_RECORD=1`) says
//! what to write. The feature tier's test proves the rest of the path with
//! the fake converter.

use super::*;

const RECORD: &str = "SESH_CORPUS_RECORD";

fn corpus() -> (PathBuf, Vec<toml::Table>) {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/files");
    let text = std::fs::read_to_string(dir.join("corpus.toml")).expect("the corpus manifest");
    let m: toml::Table = toml::from_str(&text).expect("the manifest is TOML");
    let rows = m["file"]
        .as_array()
        .expect("rows")
        .iter()
        .filter_map(|r| r.as_table().cloned())
        .collect();
    (dir, rows)
}

fn text<'a>(r: &'a toml::Table, key: &str) -> &'a str {
    r.get(key).and_then(toml::Value::as_str).unwrap_or("")
}

/// The action's own result in a tool's reply: the object or list after
/// the gateway's label.
fn result(out: &str) -> Value {
    out.char_indices()
        .filter(|(_, c)| *c == '{')
        .find_map(|(i, _)| {
            serde_json::Deserializer::from_str(&out[i..])
                .into_iter::<Value>()
                .next()?
                .ok()
        })
        .map(|v| v.get("result").cloned().unwrap_or(v))
        .unwrap_or(Value::Null)
}

/// The names `files.list` may show for a file sent as `name`, cleaned as
/// the gateway cleans one: whole, or its last part if Open WebUI kept
/// only that.
fn shown(name: &str) -> [String; 2] {
    let clean = |n: &str| -> String {
        n.replace(['"', '`', '\\'], "'")
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ")
            .chars()
            .filter(|c| !c.is_control())
            .take(80)
            .collect()
    };
    let last = name.rsplit('/').next().unwrap_or(name);
    [clean(name), clean(last)]
}

/// `token`'s upload to Open WebUI, as `upload` sends it: its id, or what
/// Open WebUI answered when it refused the file (it refuses an empty one).
fn try_upload(token: &str, name: &str, kind: &str, bytes: &[u8]) -> Result<String, String> {
    let boundary = "----sesh-stack";
    let mut body = format!(
        "--{boundary}\r\nContent-Disposition: form-data; name=\"file\"; filename=\"{name}\"\r\nContent-Type: {kind}\r\n\r\n"
    )
    .into_bytes();
    body.extend_from_slice(bytes);
    body.extend_from_slice(format!("\r\n--{boundary}--\r\n").as_bytes());
    let mut r = agent()
        .post(&format!("{WEBUI}/api/v1/files/"))
        .header("Authorization", &format!("Bearer {token}"))
        .header(
            "Content-Type",
            &format!("multipart/form-data; boundary={boundary}"),
        )
        .send(&body[..])
        .map_err(|e| e.to_string())?;
    let text = r.body_mut().read_to_string().unwrap_or_default();
    let v: Value = serde_json::from_str(&text).unwrap_or(Value::Null);
    v["id"].as_str().map(String::from).ok_or(text)
}

/// What the stack found for one row.
#[derive(Debug, Default)]
struct Found {
    /// Open WebUI refused the upload: nothing else was tried.
    refused: bool,
    chat: String,
    words: Vec<String>,
    found: Option<bool>,
}

impl Found {
    fn toml(&self) -> String {
        if self.refused {
            return "real = { upload = \"refused\" }".into();
        }
        let words: Vec<String> = self.words.iter().map(|w| format!("{w:?}")).collect();
        let found = self
            .found
            .map(|d| format!(", found = {d}"))
            .unwrap_or_default();
        format!(
            "real = {{ chat = {:?}, words = [{}]{found} }}",
            self.chat,
            words.join(", ")
        )
    }
}

pub(crate) fn the_file_corpus(s: &Stack, token: &str, agent: &str) {
    s.step(
        "specs/106",
        "every file of the corpus through the real Open WebUI, into sesh's own store and read by the real converter",
    );
    let (dir, rows) = corpus();
    let mut found: Vec<(String, Found)> = vec![];
    let mut sent: Vec<&toml::Table> = vec![];
    for r in rows.iter().filter(|r| !text(r, "file").is_empty()) {
        let name = r
            .get("name")
            .and_then(toml::Value::as_str)
            .unwrap_or(text(r, "file"));
        let bytes = std::fs::read(dir.join(text(r, "file"))).expect("a fixture");
        match try_upload(token, name, text(r, "kind"), &bytes) {
            Ok(_) => sent.push(r),
            Err(why) => {
                note(&format!("specs/103: Open WebUI refused {name}: {why}"));
                let refused = Found {
                    refused: true,
                    ..Found::default()
                };
                found.push((text(r, "id").to_string(), refused));
            }
        }
    }
    let mut list;
    // Waits for every file to be read or not; on a time-out, says what
    // the list showed last, so a stuck file is named.
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(300);
    loop {
        list = result(&s.call(agent, "files_list", json!({})));
        let done = list.as_array().is_some_and(|a| {
            a.len() >= sent.len()
                && a.iter().all(|f| {
                    let st = f["status"].as_str().unwrap_or_default();
                    st != "not read yet" && !st.starts_with("reading:")
                })
        });
        if done {
            break;
        }
        assert!(
            std::time::Instant::now() < deadline,
            "timed out after 300 s: specs/103: every file of the corpus read or not; {} sent, the list showed: {list}",
            sent.len()
        );
        std::thread::sleep(std::time::Duration::from_millis(500));
    }
    let entries = list.as_array().cloned().unwrap_or_default();
    let mut ids: Vec<(String, String)> = vec![];
    for r in &sent {
        let id = text(r, "id").to_string();
        let name = shown(
            r.get("name")
                .and_then(toml::Value::as_str)
                .unwrap_or(text(r, "file")),
        );
        let Some(e) = entries
            .iter()
            .find(|f| name.iter().any(|n| f["name"] == json!(n)))
        else {
            panic!("specs/103: {id} ({name:?}) isn't among the person's files: {list}");
        };
        let file = e["id"].as_str().unwrap_or_default().to_string();
        let chat = if e["read"] == true {
            "read".to_string()
        } else {
            e["status"]
                .as_str()
                .unwrap_or_default()
                .replacen("can't be read: ", "unread: ", 1)
        };
        let read = result(&s.call(agent, "files_read", json!({"id": file})));
        let body = read["text"].as_str().unwrap_or_default();
        // A photo's place is kept but never shown to the agent (FR-007).
        for key in ["lat", "lon", "latitude", "longitude", "gps"] {
            assert!(
                read.get(key).is_none() && read["facts"].get(key).is_none(),
                "specs/106: {id} shows its place to the agent: {read}"
            );
        }
        let words = r
            .get("today")
            .and_then(|t| t.get("words"))
            .and_then(toml::Value::as_array)
            .into_iter()
            .flatten()
            .filter_map(toml::Value::as_str)
            .filter(|w| body.contains(w))
            .map(String::from)
            .collect();
        ids.push((id.clone(), file));
        found.push((
            id,
            Found {
                chat,
                words,
                ..Found::default()
            },
        ));
    }

    // Each read file is found by its words, within the file.
    for (id, file) in &ids {
        let r = rows.iter().find(|r| text(r, "id") == id).unwrap();
        let Some(q) = r
            .get("today")
            .and_then(|t| t.get("found_by"))
            .and_then(toml::Value::as_str)
        else {
            continue;
        };
        let out = s.call(
            agent,
            "library_search",
            json!({"query": q, "kind": "file", "in": file}),
        );
        let hit = result(&out)["results"]
            .as_array()
            .is_some_and(|a| a.iter().any(|h| h["ref"] == json!(file)));
        if let Some((_, f)) = found.iter_mut().find(|(i, _)| i == id) {
            f.found = Some(hit);
        }
    }

    // Each row against its `real`; without one, or when recording, said.
    let record = std::env::var(RECORD).is_ok_and(|v| v == "1");
    let mut differences = vec![];
    for (id, f) in &found {
        let r = rows.iter().find(|r| text(r, "id") == id).unwrap();
        note(&format!("specs/106 [real] {id}: {}", f.toml()));
        let Some(real) = r.get("real").and_then(toml::Value::as_table) else {
            continue;
        };
        if record {
            continue;
        }
        if (text(real, "upload") == "refused") != f.refused {
            differences.push(format!("{id}: Open WebUI refused it: {}", f.refused));
            continue;
        }
        if f.refused {
            continue;
        }
        if text(real, "chat") != f.chat {
            differences.push(format!(
                "{id}: read: {} where {}",
                f.chat,
                text(real, "chat")
            ));
        }
        for w in real
            .get("words")
            .and_then(toml::Value::as_array)
            .into_iter()
            .flatten()
            .filter_map(toml::Value::as_str)
        {
            if !f.words.iter().any(|x| x == w) {
                differences.push(format!("{id}: its text lacks {w:?}"));
            }
        }
        let want = real.get("found").and_then(toml::Value::as_bool);
        if want.is_some() && want != f.found {
            differences.push(format!("{id}: found {:?} where {want:?}", f.found));
        }
    }
    assert!(
        differences.is_empty(),
        "specs/106: the real services differ from the corpus manifest's `real`:\n{}",
        differences.join("\n")
    );
}
