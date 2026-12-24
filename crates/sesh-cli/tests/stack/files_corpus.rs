//! The file corpus on the real services (specs/103 FR-008, specs/106): every
//! file of `fixtures/files/` sent to the real Open WebUI as a person's
//! upload, copied into sesh's own store and read by the real converter
//! (its OCR, its PDF batches, its photo facts), then found by its words.
//! A row's `real` in `corpus.toml` says what these gave; a row without one
//! is printed, so a first run (or one with `SESH_CORPUS_RECORD=1`) says
//! what to write. The feature tier's test proves the rest of the path with
//! the fake converter.
//!
//! Found means found by its words (specs/115): a search for the row's
//! `found_by`, within the file, answers with it matched by `words` or
//! `phrase`. An answer by `meaning` alone doesn't count: it needs the
//! passage's embedding, which is made after the file is read and may not
//! be there yet, and the stand-in models score unrelated words alike
//! (they hash "sjoholm" and "photo" into one bucket). A difference says
//! how the file's text starts and how the search answered.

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

/// How a search answered for `file`: the ways each of its `results` for
/// that file matched.
fn answers_for(results: &Value, file: &str) -> Vec<Vec<String>> {
    results
        .as_array()
        .into_iter()
        .flatten()
        .filter(|h| h["ref"] == json!(file))
        .map(|h| {
            h["matched"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(|w| w.as_str().map(String::from))
                .collect()
        })
        .collect()
}

/// Whether a search's `results` find `file` by its words: an answer for
/// it matched by its words as written or by a quoted phrase, never by
/// meaning alone (specs/115 FR-001).
fn found_by_its_words(results: &Value, file: &str) -> bool {
    answers_for(results, file)
        .iter()
        .any(|ways| ways.iter().any(|w| w == "words" || w == "phrase"))
}

/// How a file's text starts, for a difference's line: at most 200
/// characters, on one line.
fn start_of(text: &str) -> String {
    text.split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .chars()
        .take(200)
        .collect()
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
    /// How the file's text starts; said only in a difference.
    starts: String,
    /// The ways each of the search's answers for the file matched; said
    /// only in a difference.
    answers: Vec<Vec<String>>,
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

    /// What differs between row `id`'s `real` and this, a line each
    /// (specs/115 FR-007): each says how the file's text starts, and a
    /// difference of `found` how the search answered.
    fn differences(&self, id: &str, real: &toml::Table) -> Vec<String> {
        if (text(real, "upload") == "refused") != self.refused {
            return vec![format!("{id}: Open WebUI refused it: {}", self.refused)];
        }
        if self.refused {
            return vec![];
        }
        let starts = format!("its text starts {:?}", self.starts);
        let mut out = vec![];
        if text(real, "chat") != self.chat {
            out.push(format!(
                "{id}: read: {} where {}; {starts}",
                self.chat,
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
            if !self.words.iter().any(|x| x == w) {
                out.push(format!("{id}: its text lacks {w:?}; {starts}"));
            }
        }
        let want = real.get("found").and_then(toml::Value::as_bool);
        if want.is_some() && want != self.found {
            let ways: String = self
                .answers
                .iter()
                .map(|a| format!("{a:?}"))
                .collect::<Vec<_>>()
                .join(", ");
            let matched = if ways.is_empty() {
                String::new()
            } else {
                format!(", matched {ways}")
            };
            out.push(format!(
                "{id}: found {:?} where {want:?}; the search gave {} for the file{matched}; {starts}",
                self.found,
                self.answers.len()
            ));
        }
        out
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
    let mut list = Value::Null;
    wait_until(
        300,
        "specs/103: every file of the corpus read or not",
        || {
            list = result(&s.call(agent, "files_list", json!({})));
            list.as_array().is_some_and(|a| {
                a.len() >= sent.len()
                    && a.iter().all(|f| {
                        let st = f["status"].as_str().unwrap_or_default();
                        st != "not read yet" && !st.starts_with("reading:")
                    })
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
                starts: start_of(body),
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
        let results = &result(&out)["results"];
        if let Some((_, f)) = found.iter_mut().find(|(i, _)| i == id) {
            f.found = Some(found_by_its_words(results, file));
            f.answers = answers_for(results, file);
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
        differences.extend(f.differences(id, real));
    }
    assert!(
        differences.is_empty(),
        "specs/106: the real services differ from the corpus manifest's `real`:\n{}",
        differences.join("\n")
    );
}

#[test]
fn a_file_is_found_by_its_words_or_a_phrase_never_by_meaning_alone() {
    // specs/115 FR-001, FR-002 (contracts/found.md)
    let hit = |r#ref: &str, matched: &[&str]| json!({"ref": r#ref, "matched": matched});
    for (results, found) in [
        (json!([hit("f_1", &["words"])]), true),
        (json!([hit("f_1", &["phrase", "words"])]), true),
        (json!([hit("f_1", &["words", "meaning"])]), true),
        (json!([hit("f_1", &["phrase"])]), true),
        // Two unrelated words a stand-in model hashes alike, or any model
        // scores alike, are not the file's words.
        (json!([hit("f_1", &["meaning"])]), false),
        (
            json!([hit("f_1", &["meaning"]), hit("f_1", &["meaning"])]),
            false,
        ),
        // Another file's words aren't this one's.
        (json!([hit("f_2", &["words"])]), false),
        (
            json!([hit("f_2", &["words"]), hit("f_1", &["meaning"])]),
            false,
        ),
        // A later result by its words counts, whatever stands before it.
        (
            json!([hit("f_1", &["meaning"]), hit("f_1", &["words"])]),
            true,
        ),
        (json!([]), false),
        (Value::Null, false),
    ] {
        assert_eq!(
            found_by_its_words(&results, "f_1"),
            found,
            "specs/115: {results}"
        );
    }
}

#[test]
fn a_difference_says_how_the_text_starts_and_how_the_search_answered() {
    // specs/115 FR-007 (contracts/found.md)
    let real = |t: &str| -> toml::Table { toml::from_str(t).expect("a row's real") };
    let read = Found {
        chat: "read".into(),
        starts: start_of("Et\u{201c} eC\n5joholm  Marine Service\ninvoice 4471\n\nEngine service"),
        found: Some(false),
        ..Found::default()
    };
    // The text's start is one line, its runs of space one space.
    assert_eq!(
        read.starts,
        "Et\u{201c} eC 5joholm Marine Service invoice 4471 Engine service"
    );
    assert_eq!(start_of(&"word ".repeat(100)).chars().count(), 200);
    let want = real(
        r#"chat = "read"
words = ["Invoice 4471"]
found = true"#,
    );
    // Not found, and the search gave nothing.
    assert_eq!(
        read.differences("photo-of-page", &want),
        [
            "photo-of-page: its text lacks \"Invoice 4471\"; its text starts \"Et\u{201c} eC 5joholm Marine Service invoice 4471 Engine service\"",
            "photo-of-page: found Some(false) where Some(true); the search gave 0 for the file; its text starts \"Et\u{201c} eC 5joholm Marine Service invoice 4471 Engine service\"",
        ]
    );
    // Not found, though the search answered, by meaning alone.
    let by_meaning = Found {
        answers: vec![vec!["meaning".into()], vec!["meaning".into()]],
        words: vec!["Invoice 4471".into()],
        starts: "A page".into(),
        ..read
    };
    assert_eq!(
        by_meaning.differences("photo-of-page", &want),
        [
            "photo-of-page: found Some(false) where Some(true); the search gave 2 for the file, matched [\"meaning\"], [\"meaning\"]; its text starts \"A page\""
        ]
    );
    // Read where the record says it can't be.
    let unread = real(r#"chat = "unread: It has no text.""#);
    assert_eq!(
        by_meaning.differences("scan", &unread),
        ["scan: read: read where unread: It has no text.; its text starts \"A page\""]
    );
    // A row as its record has it differs in nothing.
    let same = Found {
        found: Some(true),
        answers: vec![vec!["words".into()]],
        ..by_meaning
    };
    assert!(same.differences("photo-of-page", &want).is_empty());
    // A refused upload is said alone, and a recorded one differs in nothing.
    let refused = Found {
        refused: true,
        ..Found::default()
    };
    assert_eq!(
        refused.differences("empty", &want),
        ["empty: Open WebUI refused it: true"]
    );
    assert!(
        refused
            .differences("empty", &real(r#"upload = "refused""#))
            .is_empty()
    );
}
