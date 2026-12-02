use super::*;

// ---- Feature 028: files in and out (specs/028-files), slice 1: files in ----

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
    assert!(a.contains("files.read({ref:"), "{a}");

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
}
