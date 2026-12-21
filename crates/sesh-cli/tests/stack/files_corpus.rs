//! The file corpus on the real services (specs/103 FR-008): every file of
//! `fixtures/files/` sent to the real Open WebUI as a person's upload and
//! read by the gateway, and the scans and one typed PDF filed in the real
//! Paperless, which reads them with its OCR. A row's `real` in
//! `corpus.toml` says what these gave; a row without one is printed, so
//! a first run (or one with `SESH_CORPUS_RECORD=1`) says what to write.
//! The feature tier's test proves the rest of the path with fakes.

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
    docs_found: Option<bool>,
}

impl Found {
    fn toml(&self) -> String {
        if self.refused {
            return "real = { upload = \"refused\" }".into();
        }
        let words: Vec<String> = self.words.iter().map(|w| format!("{w:?}")).collect();
        let docs = self
            .docs_found
            .map(|d| format!(", docs_found = {d}"))
            .unwrap_or_default();
        format!(
            "real = {{ chat = {:?}, words = [{}]{docs} }}",
            self.chat,
            words.join(", ")
        )
    }
}

pub(crate) fn the_file_corpus(s: &Stack, token: &str, agent: &str) {
    s.step(
        "specs/103",
        "every file of the corpus through the real Open WebUI and the gateway's reading, and the scans through Paperless's OCR",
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
    let mut list = Value::Null;
    wait_until(
        300,
        "specs/103: every file of the corpus read or not",
        || {
            list = result(&s.call(agent, "files_list", json!({})));
            list.as_array().is_some_and(|a| {
                a.len() >= sent.len() && a.iter().all(|f| f["status"] != "not read yet")
            })
        },
    );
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

    // The scans and one typed PDF, filed and searched after OCR.
    let filed: Vec<(&str, &str)> = sent
        .iter()
        .filter(|r| {
            let filed = r
                .get("today")
                .and_then(|t| t.get("docs"))
                .and_then(toml::Value::as_str)
                == Some("filed");
            filed && (text(r, "group") == "scan" || text(r, "id") == "letter-pdf")
        })
        .map(|r| {
            let q = if text(r, "id") == "letter-pdf" {
                "mooring"
            } else {
                "Sjoholm"
            };
            (text(r, "id"), q)
        })
        .collect();
    let mut refused_by_docs: Vec<&str> = vec![];
    for (id, _) in &filed {
        let file = &ids.iter().find(|(i, _)| i == id).unwrap().1;
        let out = s.in_run(agent, |m| {
            let r = result(&m.tool("files_ref", json!({"id": file})));
            m.tool(
                "docs_upload",
                json!({"ref": r["ref"], "title": format!("corpus {id}")}),
            )
        });
        // Paperless may refuse a file it can't read: that is what it
        // gave, and is recorded, not a failure of the step.
        if !out.contains("\"result\"") {
            note(&format!("specs/103: Paperless didn't file {id}: {out}"));
            refused_by_docs.push(*id);
        }
    }
    let deadline = std::time::Instant::now() + Duration::from_secs(300);
    let mut seen: Vec<&str> = vec![];
    while seen.len() + refused_by_docs.len() < filed.len() && std::time::Instant::now() < deadline {
        for (id, q) in &filed {
            if seen.contains(id) || refused_by_docs.contains(id) {
                continue;
            }
            let out = s.call(agent, "docs_search", json!({"query": q}));
            if out.contains(&format!("corpus {id}")) {
                seen.push(id);
            }
        }
        std::thread::sleep(Duration::from_secs(5));
    }
    for (id, f) in found.iter_mut() {
        if filed.iter().any(|(i, _)| i == id) {
            f.docs_found = Some(seen.contains(&id.as_str()));
        }
    }

    // Each row against its `real`; without one, or when recording, said.
    let record = std::env::var(RECORD).is_ok_and(|v| v == "1");
    let mut differences = vec![];
    for (id, f) in &found {
        let r = rows.iter().find(|r| text(r, "id") == id).unwrap();
        note(&format!("specs/103 [real] {id}: {}", f.toml()));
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
        let want = real.get("docs_found").and_then(toml::Value::as_bool);
        if want.is_some() && want != f.docs_found {
            differences.push(format!(
                "{id}: docs found {:?} where {want:?}",
                f.docs_found
            ));
        }
    }
    assert!(
        differences.is_empty(),
        "specs/103: the real services differ from the corpus manifest's `real`:\n{}",
        differences.join("\n")
    );
}
