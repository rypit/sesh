use super::*;

// ---- Feature 028: files in and out (specs/028-files): slices 1 and 2 ----

const SAM_AGENT: &str = "sam-agent";
const BEN_AGENT: &str = "ben-agent";

/// A 64×64 PNG, red on the left and blue on the right.
const PNG: &str = "iVBORw0KGgoAAAANSUhEUgAAAEAAAABACAIAAAAlC+aJAAAAUElEQVR4nO3PsQkAAAzDsPz/dHpFliLwbFCaTBvvu94DAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAPAAcuOzw4j9XSHcAAAAASUVORK5CYII=";

/// Uploads a file to Open WebUI as the person `token` is, the way its
/// interface does (`POST /api/v1/files/`, multipart); the file's id.
fn upload(token: &str, name: &str, kind: &str, bytes: &[u8]) -> String {
    let boundary = "----sesh-files-stack";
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
        .unwrap_or_else(|e| panic!("uploading {name}: {e}"));
    let text = r.body_mut().read_to_string().unwrap_or_default();
    let v: Value = serde_json::from_str(&text).unwrap_or(Value::Null);
    v["id"]
        .as_str()
        .unwrap_or_else(|| panic!("no id for {name}: {text}"))
        .to_string()
}

fn uuid(n: u32) -> String {
    format!("00000000-0000-4000-8000-{:012x}", n + std::process::id())
}

/// A new stored chat with `agent`, opened by a message with files
/// attached, as the interface sends it; the agent's reply.
fn chat_with_files(
    token: &str,
    agent: &str,
    n: u32,
    text: &str,
    files: &[(&str, &str, &str)],
) -> String {
    let items: Vec<Value> = files
        .iter()
        .map(|(id, name, kind)| {
            json!({"type": "file", "id": id, "url": id, "name": name,
                "content_type": kind, "status": "uploaded"})
        })
        .collect();
    let (s, body) = call(
        "POST",
        &format!("{WEBUI}/api/chat/completions"),
        Some(token),
        Some(
            json!({"model": agent, "stream": false, "parent_id": null, "id": uuid(n * 2),
            "messages": [{"role": "user", "content": text}],
            "user_message": {"id": uuid(n * 2 + 1), "role": "user", "content": text, "files": items},
            "files": items}),
        ),
    );
    assert_eq!(s, 200, "chat with files via Open WebUI failed: {body}");
    // Open WebUI adds nothing of its own about the files (FR-006).
    assert!(
        body.get("sources").is_none(),
        "FR-006: Open WebUI added the file itself: {body}"
    );
    body.pointer("/choices/0/message/content")
        .and_then(Value::as_str)
        .unwrap_or_else(|| panic!("no answer: {body}"))
        .to_string()
}

/// The newest agent turn the stub got: the one request kind that offers
/// tools. (The router names the model behind an alias, so the stub
/// can't tell aliases apart by name.)
fn last_turn(stack: &Stack) -> Value {
    stack
        .stub_requests()
        .into_iter()
        .rev()
        .find(|r| r["tools"].as_array().is_some_and(|t| !t.is_empty()))
        .expect("an agent's turn reached the model")
}

#[test]
#[ignore = "needs Docker and the dev images; run with `make stack-test`"]
pub(crate) fn files_stack() {
    let stack = Stack::new("files-stack");
    stack.sesh_ok(&["init", "--stub"]);
    stack.sesh_ok(&["user", "add", "sam"]);
    stack.sesh_ok(&["user", "add", "ben"]);
    for (a, owner) in [(SAM_AGENT, "sam"), (BEN_AGENT, "ben")] {
        stack.sesh_ok(&[
            "agent",
            "add",
            a,
            "--connectors",
            "files,library",
            "--runtime",
            "agents-sdk",
            "--owner",
            owner,
        ]);
    }
    let env = [("STUB_SCRIPT", "agent")];
    let up = stack.sesh_env(&env, &["up"]);
    assert!(
        up.status.success(),
        "sesh up: {}{}",
        String::from_utf8_lossy(&up.stdout),
        String::from_utf8_lossy(&up.stderr)
    );
    let users = stack.chat_users(&["sam", "ben"], &env);
    let (sam, ben) = (users[0].clone(), users[1].clone());
    // The model entries were just made: Open WebUI keeps its model list
    // for a moment, and reads each entry's settings from it.
    model_ids(&sam);
    let (_, checks) = stack.doctor();
    assert_eq!(status_of(&checks, "webui-features"), "pass", "{checks}");

    // US1: a document sent with a message. The agent is told of it by the
    // gateway, reads it through the gateway, and answers from it.
    let note = upload(
        &sam,
        "boiler note.txt",
        "text/plain",
        b"The boiler was serviced by Hallvard on 14 March.\n",
    );
    let a = chat_with_files(
        &sam,
        SAM_AGENT,
        1,
        "[agent:files] what does the note say?",
        &[(&note, "boiler note.txt", "text/plain")],
    );
    assert!(a.starts_with("Files: "), "US1: {a}");
    assert!(
        a.contains("serviced by Hallvard on 14 March"),
        "SC-001: {a}"
    );
    let turn = last_turn(&stack);
    let block = turn["files"]
        .as_str()
        .unwrap_or_else(|| panic!("no files block reached the model: {turn}"));
    assert!(block.starts_with("Files in this conversation."), "{block}");
    assert!(
        block.contains("\"boiler note.txt\" (text/plain, 49 B), sent with this message"),
        "FR-003: {block}"
    );
    // The gateway's channel read it once, and described it.
    assert_eq!(
        stack.sql("SELECT state || '|' || origin FROM files WHERE owner = 'sam'"),
        "read|sent"
    );
    assert!(
        block.contains("A file that starts: The boiler was serviced"),
        "FR-002: {block}"
    );
    assert_ne!(
        stack.audit_count(
            "connector = 'model' AND method = 'describe-file' AND outcome = 'allowed'"
        ),
        0
    );

    // An image: read by the model as an image, on the channel; nothing
    // but text reaches the agent's model.
    use base64::Engine;
    let png = base64::engine::general_purpose::STANDARD
        .decode(PNG)
        .unwrap();
    let photo = upload(&sam, "IMG_0042.png", "image/png", &png);
    let a = chat_with_files(
        &sam,
        SAM_AGENT,
        2,
        "[agent:files] what is in the picture?",
        &[(&photo, "IMG_0042.png", "image/png")],
    );
    assert!(a.contains("An image the stub model was handed"), "US1: {a}");
    let turn = last_turn(&stack);
    assert!(
        turn.get("attachments").is_none(),
        "SC-003: something but text reached the agent's model: {turn}"
    );
    assert!(
        turn["files"]
            .as_str()
            .unwrap()
            .contains("\"IMG_0042.png\" (image/png"),
        "{turn}"
    );
    assert_ne!(
        stack.audit_count("connector = 'model' AND method = 'read-image' AND outcome = 'allowed'"),
        0
    );
    // The image went to a model as an image, in a call that offers no
    // tools: the channel's.
    assert!(
        stack
            .stub_requests()
            .iter()
            .any(|r| r["attachments"] == 1 && r["tools"].as_array().is_some_and(Vec::is_empty)),
        "FR-002: the image wasn't read as an image"
    );

    // FR-004a: the file's text is in the person's index, found by an
    // exact phrase, with the way to read on.
    let a = webui_chat(&sam, SAM_AGENT, "[agent:find-file] where is that note?");
    assert!(
        a.starts_with("Found: ") && a.contains("serviced by Hallvard"),
        "FR-004a: {a}"
    );
    // The way to read on is in the result itself, which the stub's reply
    // doesn't paste (specs/034 FR-021): the same search, as sam's agent.
    let mut sams = Mcp::connect(&stack.token(SAM_AGENT)).expect("sam's agent connects");
    let out = sams.execute(
        "async () => await library.search({ query: \"\\\"serviced by Hallvard\\\"\", kind: \"file\" })",
    );
    assert!(
        out.contains("serviced by Hallvard") && out.contains("files.read({ref:"),
        "FR-004a: {out}"
    );

    // US1 scenario 7, SC-004: ben's agent has none of it.
    let mut bens = Mcp::connect(&stack.token(BEN_AGENT)).expect("ben's agent connects");
    let out = bens.execute("async () => await files.list()");
    assert!(
        !out.contains("boiler") && !out.contains("IMG_0042"),
        "SC-004: {out}"
    );
    let sams_ref = stack.sql("SELECT ref FROM files WHERE owner = 'sam' AND kind = 'text/plain'");
    let out = bens.execute(&format!(
        "async () => await files.read({{ ref: \"{sams_ref}\" }})"
    ));
    assert!(
        out.contains("no such file") && !out.contains("Hallvard"),
        "SC-004: {out}"
    );
    let out = bens.execute(
        "async () => await library.search({ query: \"boiler Hallvard\", kind: \"file\" })",
    );
    assert!(!out.contains("Hallvard"), "SC-004: {out}");
    // His own file is his.
    let his = upload(
        &ben,
        "ben.txt",
        "text/plain",
        b"Ben's code word is marigold.\n",
    );
    let out = bens.execute("async () => { const all = await files.list(); return await files.read({ ref: all[0].ref }); }");
    assert!(out.contains("marigold"), "{out}");
    let mut sams = Mcp::connect(&stack.token(SAM_AGENT)).expect("sam's agent connects");
    let out = sams.execute("async () => await files.list()");
    assert!(
        out.contains("boiler note.txt") && !out.contains("ben.txt"),
        "SC-004: {out}"
    );
    // Open WebUI itself gives ben's key nothing of sam's.
    let (s, _) = call(
        "GET",
        &format!("{WEBUI}/api/v1/files/{note}"),
        Some(&ben),
        None,
    );
    assert_ne!(s, 200, "Open WebUI gave ben sam's file");
    let _ = his;

    // FR-016: no name, description or text of a file in the audit log.
    for text in [
        "boiler",
        "Hallvard",
        "IMG_0042",
        "marigold",
        "stub model was handed",
    ] {
        assert_eq!(
            stack.audit_count(&format!("audit::text LIKE '%{text}%'")),
            0,
            "FR-016: {text} is in the audit log"
        );
    }
    assert_ne!(
        stack.audit_count("connector = 'files' AND method = 'read' AND reason LIKE 'text/plain,%'"),
        0
    );

    // US4 (FR-014, SC-006): deleted in Open WebUI's own way, the file is
    // gone for the agent at its next use, and from the index.
    let r = agent()
        .delete(&format!("{WEBUI}/api/v1/files/{note}"))
        .header("Authorization", &format!("Bearer {sam}"))
        .call();
    assert!(r.is_ok(), "deleting the file as sam: {r:?}");
    let out = sams.execute(&format!(
        "async () => await files.read({{ ref: \"{sams_ref}\" }})"
    ));
    assert!(out.contains("no such file"), "SC-006: {out}");
    assert_eq!(
        stack.sql(&format!(
            "SELECT count(*) FROM files WHERE ref = '{sams_ref}'"
        )),
        "0"
    );
    assert_eq!(
        stack.sql(&format!(
            "SELECT count(*) FROM index_items WHERE ref = '{sams_ref}'"
        )),
        "0",
        "its index item went too"
    );
    let out = sams.execute("async () => await library.search({ query: \"\\\"serviced by Hallvard\\\"\", kind: \"file\" })");
    assert!(!out.contains("Hallvard"), "SC-006: {out}");
    // The image is still there.
    let out = sams.execute("async () => await files.list()");
    assert!(
        out.contains("IMG_0042.png") && !out.contains("boiler"),
        "{out}"
    );

    // ---- Slice 2: files out ----

    // US2: asked for a file, the agent writes one and hands it over. The
    // reply's stream carries the gateway's file card, and nothing of the
    // file in its text.
    const TABLE: &str = "line,price\nNordline,240\nSkarv,310\n";
    let sam_id = stack.webui_id("sam");
    let stream = relay_stream(
        &stack,
        SAM_AGENT,
        &sam_id,
        "[agent:make-file] put the ferry prices in a file",
    );
    let cards = file_events(&stream);
    assert_eq!(cards.len(), 1, "US2: one files event: {stream}");
    let items = cards[0].as_array().unwrap();
    assert_eq!(items.len(), 1, "{stream}");
    let made = items[0]["id"].as_str().unwrap().to_string();
    assert_eq!(items[0]["name"], "ferry-prices.csv");
    assert_eq!(items[0]["type"], "file");
    assert_eq!(items[0]["content_type"], "text/csv");
    // It is among sam's own files in Open WebUI, byte for byte, and
    // nobody else's.
    let got = agent()
        .get(&format!("{WEBUI}/api/v1/files/{made}/content"))
        .header("Authorization", &format!("Bearer {sam}"))
        .call()
        .expect("sam downloads the file")
        .body_mut()
        .read_to_string()
        .unwrap();
    assert_eq!(got, TABLE, "SC-005");
    let (s, _) = call(
        "GET",
        &format!("{WEBUI}/api/v1/files/{made}"),
        Some(&ben),
        None,
    );
    assert_ne!(s, 200, "Open WebUI gave ben sam's made file");
    // The gateway's entry: made by the agent, its text known and indexed.
    assert_eq!(
        stack.sql("SELECT origin || '|' || state || '|' || kind FROM files WHERE owner = 'sam' AND name = 'ferry-prices.csv'"),
        "made|read|text/csv"
    );
    let out = sams.execute(
        "async () => await library.search({ query: \"\\\"Nordline,240\\\"\", kind: \"file\" })",
    );
    assert!(
        out.contains("Nordline") && out.contains("ferry-prices.csv"),
        "FR-007: {out}"
    );
    let out = bens.execute("async () => await files.list()");
    assert!(!out.contains("ferry-prices"), "SC-004: {out}");
    // Each change was audited before it ran, with no name or text.
    for m in ["write", "give"] {
        assert_ne!(
            stack.audit_count(&format!(
                "connector = 'files' AND method = '{m}' AND outcome = 'attempted'"
            )),
            0,
            "{m}"
        );
    }
    for text in ["ferry-prices", "Nordline", "Skarv"] {
        assert_eq!(
            stack.audit_count(&format!("audit::text LIKE '%{text}%'")),
            0,
            "FR-016: {text} is in the audit log"
        );
    }
    // A reply with no hand-over has no file card.
    let quiet = relay_stream(&stack, SAM_AGENT, &sam_id, "[agent:whoami] hello");
    assert!(file_events(&quiet).is_empty(), "{quiet}");
    // Handing over needs a reference that is the agent's owner's.
    let made_ref =
        stack.sql("SELECT ref FROM files WHERE owner = 'sam' AND name = 'ferry-prices.csv'");
    let out = bens.execute(&format!(
        "async () => await files.give({{ ref: \"{made_ref}\" }})"
    ));
    assert!(out.contains("no such file"), "SC-004: {out}");

    // Through Open WebUI itself: a streamed turn in a stored chat ends
    // with the file on the reply's message, where its card is drawn.
    let chat = stored_stream(
        &sam,
        SAM_AGENT,
        9,
        "[agent:make-file] and once more, in this chat",
    );
    let mut files: Vec<Value> = vec![];
    wait_until(
        60,
        "FR-008: the reply's message in Open WebUI has its file",
        || {
            let (_, c) = call(
                "GET",
                &format!("{WEBUI}/api/v1/chats/{chat}"),
                Some(&sam),
                None,
            );
            files = c["chat"]["history"]["messages"]
                .as_object()
                .into_iter()
                .flat_map(|m| m.values())
                .filter(|m| m["role"] == "assistant")
                .find_map(|m| m["files"].as_array().filter(|f| !f.is_empty()).cloned())
                .unwrap_or_default();
            !files.is_empty()
        },
    );
    assert_eq!(files.len(), 1, "{files:?}");
    assert_eq!(files[0]["name"], "ferry-prices.csv");
    assert_eq!(files[0]["type"], "file");

    // ---- Slice 3: made documents and the operator ----

    // US2 scenarios 2 and 6: asked for a report, the agent has the
    // gateway make a PDF and a spreadsheet and hands both over.
    let stream = relay_stream(
        &stack,
        SAM_AGENT,
        &sam_id,
        "[agent:make-docs] a report on the ferry prices, please",
    );
    let cards = file_events(&stream);
    assert_eq!(cards.len(), 1, "one files event: {stream}");
    let items = cards[0].as_array().unwrap().clone();
    let named = |n: &str| {
        items
            .iter()
            .find(|i| i["name"] == n)
            .unwrap_or_else(|| panic!("no card for {n}: {stream}"))
            .clone()
    };
    let download = |id: &str| {
        agent()
            .get(&format!("{WEBUI}/api/v1/files/{id}/content"))
            .header("Authorization", &format!("Bearer {sam}"))
            .call()
            .expect("sam downloads the document")
            .body_mut()
            .read_to_vec()
            .unwrap()
    };
    let has = |bytes: &[u8], what: &str| bytes.windows(what.len()).any(|w| w == what.as_bytes());
    let pdf_card = named("ferry-report.pdf");
    assert_eq!(pdf_card["content_type"], "application/pdf");
    let pdf = download(pdf_card["id"].as_str().unwrap());
    assert!(pdf.starts_with(b"%PDF-") && has(&pdf, "%%EOF"), "not a PDF");
    for bad in [
        "/JavaScript",
        "/OpenAction",
        "/URI",
        "/Launch",
        "/AcroForm",
        "/EmbeddedFile",
    ] {
        assert!(!has(&pdf, bad), "US2.6: the PDF holds {bad}");
    }
    let sheet_card = named("ferry-report.xlsx");
    let sheet = download(sheet_card["id"].as_str().unwrap());
    assert!(sheet.starts_with(b"PK\x03\x04"), "not a spreadsheet");
    // What the agent wrote can be read back and found, formula-shaped
    // text included, as text.
    let out = sams.execute(
        "async () => { const all = await files.list(); const f = all.find((x) => x.name === \"ferry-report.xlsx\"); return await files.read({ ref: f.ref }); }",
    );
    assert!(
        out.contains("Nordline") && out.contains("=SUM(B2:B3)"),
        "{out}"
    );
    let out = sams.execute(
        "async () => await library.search({ query: \"\\\"cheapest this spring\\\"\", kind: \"file\" })",
    );
    assert!(out.contains("ferry-report.pdf"), "FR-007: {out}");
    // Text the PDF can't set is refused in plain words, and nothing is added.
    let before = stack.sql("SELECT count(*) FROM files WHERE owner = 'sam'");
    let out = sams.execute(
        "async () => await files.make({ filename: \"x.pdf\", content: [{ text: \"会议记录\" }] })",
    );
    assert!(out.contains("Latin, Greek and Cyrillic"), "{out}");
    assert_eq!(
        stack.sql("SELECT count(*) FROM files WHERE owner = 'sam'"),
        before
    );

    // US4 scenario 3 (FR-015): the operator lists and removes, and no
    // name is printed.
    let (_, checks) = stack.doctor();
    assert_eq!(status_of(&checks, "files"), "pass", "{checks}");
    let listed = stack.sesh_ok(&["files", "list", "sam"]);
    assert!(
        listed.contains("application/pdf") && listed.contains("made"),
        "{listed}"
    );
    for name in ["ferry", "IMG_0042", "report"] {
        assert!(
            !listed.contains(name),
            "FR-015: a name was printed: {listed}"
        );
    }
    assert!(
        stack
            .sesh_ok(&["files", "list", "ben"])
            .contains("text/plain")
    );
    let pdf_ref =
        stack.sql("SELECT ref FROM files WHERE owner = 'sam' AND name = 'ferry-report.pdf'");
    // ben's name with sam's reference removes nothing.
    let no = stack.sesh(&["files", "remove", "ben", &pdf_ref]);
    assert!(!no.status.success(), "removed sam's file as ben's");
    let out = stack.sesh_ok(&["files", "remove", "sam", &pdf_ref]);
    assert!(out.contains("removed"), "{out}");
    let (s, _) = call(
        "GET",
        &format!("{WEBUI}/api/v1/files/{}", pdf_card["id"].as_str().unwrap()),
        Some(&sam),
        None,
    );
    assert_ne!(s, 200, "FR-015: the removed file is still in Open WebUI");
    let out = sams.execute("async () => await files.list()");
    assert!(
        !out.contains("ferry-report.pdf") && out.contains("ferry-report.xlsx"),
        "{out}"
    );
    let out = stack.sesh_ok(&["files", "remove", "sam", "--all"]);
    assert!(out.contains("files of sam's"), "{out}");
    assert_eq!(
        stack.sql("SELECT count(*) FROM files WHERE owner = 'sam'"),
        "0"
    );
    assert_eq!(
        stack.sql("SELECT count(*) FROM index_items WHERE owner = 'sam' AND kind = 'file'"),
        "0"
    );
    // ben's are untouched.
    assert_ne!(
        stack.sql("SELECT count(*) FROM files WHERE owner = 'ben'"),
        "0"
    );
    for text in ["ferry-report", "cheapest", "Nordline"] {
        assert_eq!(
            stack.audit_count(&format!("audit::text LIKE '%{text}%'")),
            0,
            "FR-016: {text} is in the audit log"
        );
    }
}

/// The file lists of the `files` events in a streamed reply.
fn file_events(stream: &str) -> Vec<Value> {
    stream
        .lines()
        .filter_map(|l| l.strip_prefix("data: "))
        .filter_map(|d| serde_json::from_str::<Value>(d).ok())
        .filter(|v| v["event"]["type"] == "files")
        .map(|v| v["event"]["data"]["files"].clone())
        .collect()
}

/// A streamed turn in a new stored chat, sent to Open WebUI as its
/// interface sends one; the chat's id once the reply has ended.
fn stored_stream(token: &str, agent_name: &str, n: u32, text: &str) -> String {
    let body = json!({"model": agent_name, "stream": true, "parent_id": null, "id": uuid(n * 2),
        "messages": [{"role": "user", "content": text}],
        "user_message": {"id": uuid(n * 2 + 1), "role": "user", "content": text}});
    let mut r = agent()
        .post(&format!("{WEBUI}/api/chat/completions"))
        .header("Authorization", &format!("Bearer {token}"))
        .send_json(&body)
        .unwrap_or_else(|e| panic!("a streamed chat via Open WebUI: {e}"));
    let out = r.body_mut().read_to_string().unwrap_or_default();
    // Open WebUI works a stored chat's streamed turn itself and answers
    // at once; the reply lands in the chat's record.
    let _ = out;
    // The newest chat is this one.
    let (_, chats) = call("GET", &format!("{WEBUI}/api/v1/chats/"), Some(token), None);
    chats[0]["id"]
        .as_str()
        .unwrap_or_else(|| panic!("no chat was stored: {chats} after {out}"))
        .to_string()
}
