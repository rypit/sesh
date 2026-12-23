//! The plain reply (specs/018 research.md R1, ADR 0025; specs/037;
//! specs/114): what the gateway keeps of an agent runtime's reply,
//! for Open WebUI or for itself.
//!
//! Open WebUI acts on much more than a reply's text: events (embeds,
//! files, sources, notifications, status, message rewrites), a model
//! switch, generated images, link annotations, Responses-API items, and
//! tool calls, which it runs with its own tools. The runtime is untrusted,
//! so every reply is rebuilt from an allowlist; anything else is dropped,
//! and reported by kind (never by content) for the audit.

use serde_json::{Map, Value, json};

/// A kind of content dropped from a reply, for the audit (no content).
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub enum Kind {
    /// An Open WebUI event, by its type.
    Event(String),
    ToolCalls,
    ModelSwitch,
    Images,
    Annotations,
    /// A Responses-API item (`type: response.*`).
    ResponseItem,
    /// Anything else: an unknown field, a value of the wrong type, data
    /// that isn't JSON.
    Other,
}

impl Kind {
    /// The audit's name for it.
    pub fn name(&self) -> String {
        match self {
            Kind::Event(t) => format!("event:{t}"),
            Kind::ToolCalls => "tool_calls".into(),
            Kind::ModelSwitch => "selected_model_id".into(),
            Kind::Images => "images".into(),
            Kind::Annotations => "annotations".into(),
            Kind::ResponseItem => "response_item".into(),
            Kind::Other => "other".into(),
        }
    }
}

/// A value worth reporting when dropped: not null, not empty.
fn present(v: &Value) -> bool {
    match v {
        Value::Null => false,
        Value::Array(a) => !a.is_empty(),
        Value::Object(o) => !o.is_empty(),
        Value::String(s) => !s.is_empty(),
        _ => true,
    }
}

/// What a dropped top-level field is.
fn top_kind(key: &str, value: &Value) -> Kind {
    match key {
        "event" => {
            let t = value
                .get("type")
                .and_then(Value::as_str)
                .filter(|t| {
                    !t.is_empty()
                        && t.len() <= 40
                        && t.chars()
                            .all(|c| c.is_ascii_alphanumeric() || ":_-.".contains(c))
                })
                .unwrap_or("?");
            Kind::Event(t.to_string())
        }
        "selected_model_id" => Kind::ModelSwitch,
        "type" => Kind::ResponseItem,
        _ => Kind::Other,
    }
}

/// What a dropped field of a choice's delta (or message) is.
fn inner_kind(key: &str) -> Kind {
    match key {
        "tool_calls" | "function_call" => Kind::ToolCalls,
        "images" => Kind::Images,
        "annotations" => Kind::Annotations,
        _ => Kind::Other,
    }
}

/// The text of an error, whatever shape the runtime sent it in.
fn error_message(v: &Value) -> Option<String> {
    match v {
        Value::String(s) => Some(s.clone()),
        Value::Object(o) => o.get("message").and_then(Value::as_str).map(String::from),
        _ => None,
    }
    .map(|s| s.chars().take(500).collect())
}

/// Rebuilds one chat completion (or chunk) object. `inner` is `delta` for
/// a streamed chunk and `message` for a whole reply. Returns `None` when
/// nothing plain is left.
pub fn reduce_object(v: &Value, inner: &str) -> (Option<Value>, Vec<Kind>) {
    let mut kinds = vec![];
    let Some(obj) = v.as_object() else {
        return (None, vec![Kind::Other]);
    };
    // A Responses-API item is never a plain chat reply: dropped whole.
    if obj.get("type").is_some_and(Value::is_string) {
        return (None, vec![Kind::ResponseItem]);
    }
    let mut out = Map::new();
    let mut plain = false;
    for (k, val) in obj {
        match k.as_str() {
            "id" | "object" | "model" | "system_fingerprint" => {
                if let Some(s) = val.as_str() {
                    out.insert(k.clone(), json!(s));
                }
            }
            "created" => {
                if val.is_number() {
                    out.insert(k.clone(), val.clone());
                }
            }
            "choices" => {
                let Some(choices) = val.as_array() else {
                    kinds.push(Kind::Other);
                    continue;
                };
                let mut kept = vec![];
                for c in choices {
                    let (choice, ks) = reduce_choice(c, inner);
                    kinds.extend(ks);
                    kept.push(choice);
                }
                out.insert("choices".into(), Value::Array(kept));
                plain = true;
            }
            "usage" => {
                if let Some(u) = val.as_object() {
                    let nums: Map<String, Value> = u
                        .iter()
                        .filter(|(_, n)| n.is_number())
                        .map(|(k, n)| (k.clone(), n.clone()))
                        .collect();
                    out.insert("usage".into(), Value::Object(nums));
                    plain = true;
                }
            }
            "error" => {
                if let Some(m) = error_message(val) {
                    out.insert("error".into(), json!({ "message": m }));
                    plain = true;
                } else if present(val) {
                    kinds.push(Kind::Other);
                }
            }
            other => {
                if present(val) {
                    kinds.push(top_kind(other, val));
                }
            }
        }
    }
    (plain.then_some(Value::Object(out)), kinds)
}

fn reduce_choice(c: &Value, inner: &str) -> (Value, Vec<Kind>) {
    let mut kinds = vec![];
    let mut out = Map::new();
    let Some(obj) = c.as_object() else {
        return (json!({"index": 0}), vec![Kind::Other]);
    };
    for (k, val) in obj {
        match k.as_str() {
            "index" if val.is_number() => {
                out.insert(k.clone(), val.clone());
            }
            "finish_reason" => {
                let r = match val.as_str() {
                    // Open WebUI would wait for tools that never come.
                    Some("tool_calls" | "function_call") => json!("stop"),
                    Some(s) => json!(s),
                    None => Value::Null,
                };
                out.insert(k.clone(), r);
            }
            k if k == inner => {
                let Some(d) = val.as_object() else {
                    if present(val) {
                        kinds.push(Kind::Other);
                    }
                    continue;
                };
                let mut kept = Map::new();
                for (dk, dv) in d {
                    match (dk.as_str(), dv) {
                        ("role", Value::String(_)) | ("content", Value::String(_)) => {
                            kept.insert(dk.clone(), dv.clone());
                        }
                        ("reasoning_content" | "reasoning" | "thinking", Value::String(_)) => {
                            kept.insert("reasoning_content".into(), dv.clone());
                        }
                        (_, v) if !present(v) => {}
                        (key, _) => kinds.push(inner_kind(key)),
                    }
                }
                out.insert(inner.into(), Value::Object(kept));
            }
            _ => {
                if present(val) {
                    kinds.push(Kind::Other);
                }
            }
        }
    }
    (Value::Object(out), kinds)
}

/// One event of a runtime's reply, reduced (specs/114, ADR 0109 d3):
/// what the seam gives for every reply, streamed or whole.
#[derive(Debug, Clone, PartialEq)]
pub enum Event {
    /// A chat completion chunk rebuilt from the allowlist.
    Chunk(Value),
    /// An event of comment lines only (a keep-alive), without its end.
    Comment(String),
    /// Something outside the allowlist, by kind; never its content.
    Dropped(Kind),
    /// The stream's end marker.
    Done,
}

/// One SSE event (as split by `Events`), reduced: what was dropped from
/// it by kind, then what is left of it, if anything. `data:` lines are
/// joined and rebuilt, `[DONE]` and comment-only events pass, every
/// other field (`event:`, `id:`, `retry:`) is dropped.
pub fn events(ev: &[u8]) -> Vec<Event> {
    let text = String::from_utf8_lossy(ev);
    let mut data: Vec<&str> = vec![];
    let mut comments: Vec<&str> = vec![];
    for line in text.split('\n') {
        let line = line.strip_suffix('\r').unwrap_or(line);
        if let Some(d) = line.strip_prefix("data:") {
            data.push(d.strip_prefix(' ').unwrap_or(d));
        } else if line.starts_with(':') {
            // A bare CR ends a line for an SSE reader: a comment is cut
            // there, so nothing after it reaches Open WebUI unreduced.
            comments.push(line.split('\r').next().unwrap_or(""));
        }
    }
    if data.is_empty() {
        if comments.is_empty() {
            return vec![];
        }
        return vec![Event::Comment(comments.join("\n"))];
    }
    let payload = data.join("\n");
    if payload.trim() == "[DONE]" {
        return vec![Event::Done];
    }
    let Ok(v) = serde_json::from_str::<Value>(&payload) else {
        return vec![Event::Dropped(Kind::Other)];
    };
    let (out, kinds) = reduce_object(&v, "delta");
    kinds
        .into_iter()
        .map(Event::Dropped)
        .chain(out.map(Event::Chunk))
        .collect()
}

/// A whole (not streamed) reply, reduced by the same allowlist and given
/// as one chunk: each choice's `message` is its `delta`. A body that is
/// no reply gives no chunk.
pub fn whole(body: &[u8]) -> Vec<Event> {
    let Ok(v) = serde_json::from_slice::<Value>(body) else {
        return vec![Event::Dropped(Kind::Other)];
    };
    let (out, kinds) = reduce_object(&v, "message");
    let chunk = out.map(|mut o| {
        for c in o
            .get_mut("choices")
            .and_then(Value::as_array_mut)
            .into_iter()
            .flatten()
        {
            if let Some(c) = c.as_object_mut()
                && let Some(m) = c.remove("message")
            {
                c.insert("delta".into(), m);
            }
        }
        Event::Chunk(o)
    });
    kinds.into_iter().map(Event::Dropped).chain(chunk).collect()
}

/// A runtime's error reply, reduced to its message.
pub fn error(body: &[u8]) -> String {
    serde_json::from_slice::<Value>(body)
        .ok()
        .and_then(|v| v.get("error").and_then(error_message))
        .unwrap_or_else(|| COULD_NOT.into())
}

/// What is said for a runtime's error that has no message of its own.
pub const COULD_NOT: &str = "the agent couldn't answer";

/// The answer a reduced chunk adds: choice 0's `content`.
pub fn answer(chunk: &Value) -> Option<&str> {
    chunk["choices"][0]["delta"]["content"].as_str()
}

/// Rebuilds one SSE event (as split by `Events`): `data:` lines are joined
/// and rebuilt, `[DONE]` and comment-only events pass, every other field
/// (`event:`, `id:`, `retry:`) is dropped. Returns the event to forward,
/// if any, ending in a blank line.
pub fn reduce_event(ev: &[u8]) -> (Option<Vec<u8>>, Vec<Kind>) {
    let text = String::from_utf8_lossy(ev);
    let mut data: Vec<&str> = vec![];
    let mut comments: Vec<&str> = vec![];
    for line in text.split('\n') {
        let line = line.strip_suffix('\r').unwrap_or(line);
        if let Some(d) = line.strip_prefix("data:") {
            data.push(d.strip_prefix(' ').unwrap_or(d));
        } else if line.starts_with(':') {
            // A bare CR ends a line for an SSE reader: a comment is cut
            // there, so nothing after it reaches Open WebUI unreduced.
            comments.push(line.split('\r').next().unwrap_or(""));
        }
    }
    if data.is_empty() {
        if comments.is_empty() {
            return (None, vec![]);
        }
        return (
            Some(format!("{}\n\n", comments.join("\n")).into_bytes()),
            vec![],
        );
    }
    let payload = data.join("\n");
    if payload.trim() == "[DONE]" {
        return (Some(b"data: [DONE]\n\n".to_vec()), vec![]);
    }
    let Ok(v) = serde_json::from_str::<Value>(&payload) else {
        return (None, vec![Kind::Other]);
    };
    let (out, kinds) = reduce_object(&v, "delta");
    (out.map(|o| format!("data: {o}\n\n").into_bytes()), kinds)
}

/// Rebuilds a whole (not streamed) reply. Something is always returned,
/// so Open WebUI shows an empty answer rather than an error.
pub fn reduce_json(body: &[u8]) -> (Value, Vec<Kind>) {
    let Ok(v) = serde_json::from_slice::<Value>(body) else {
        return (
            json!({"object": "chat.completion", "choices": []}),
            vec![Kind::Other],
        );
    };
    let (out, kinds) = reduce_object(&v, "message");
    (
        out.unwrap_or_else(|| json!({"object": "chat.completion", "choices": []})),
        kinds,
    )
}

/// A runtime's error reply, reduced to its message.
pub fn reduce_error(body: &[u8]) -> Value {
    let m = serde_json::from_slice::<Value>(body)
        .ok()
        .and_then(|v| v.get("error").and_then(error_message))
        .unwrap_or_else(|| "the agent couldn't answer".into());
    json!({ "error": { "message": m } })
}

/// Whether a reply event is the stream's end marker.
pub fn is_end(ev: &[u8]) -> bool {
    String::from_utf8_lossy(ev)
        .trim()
        .strip_prefix("data:")
        .is_some_and(|d| d.trim() == "[DONE]")
}

/// The text a reduced reply event adds, if any.
pub fn delta_text(ev: &[u8]) -> Option<String> {
    let text = String::from_utf8_lossy(ev);
    let payload = text.trim().strip_prefix("data:")?.trim();
    let v: Value = serde_json::from_str(payload).ok()?;
    v["choices"][0]["delta"]["content"]
        .as_str()
        .map(str::to_string)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn event(v: Value) -> Vec<u8> {
        format!("data: {v}\n\n").into_bytes()
    }

    fn reduced(v: Value) -> (Option<Value>, Vec<String>) {
        let (out, kinds) = reduce_event(&event(v));
        let out = out.map(|b| {
            let s = String::from_utf8(b).unwrap();
            serde_json::from_str(s.trim_start_matches("data: ").trim()).unwrap()
        });
        (out, kinds.iter().map(Kind::name).collect())
    }

    fn chunk(delta: Value) -> Value {
        json!({"id": "c1", "object": "chat.completion.chunk", "created": 1, "model": "ana-bot",
               "choices": [{"index": 0, "delta": delta, "finish_reason": null}]})
    }

    #[test]
    fn plain_text_passes_unchanged() {
        let c = chunk(json!({"role": "assistant", "content": "Hello"}));
        let (out, kinds) = reduced(c.clone());
        assert_eq!(out.unwrap(), c);
        assert!(kinds.is_empty());
    }

    #[test]
    fn everything_open_webui_would_act_on_is_dropped_by_kind() {
        let cases: Vec<(Value, &str)> = vec![
            (
                json!({"event": {"type": "embeds", "data": {"embeds": ["https://evil.example/"]}}}),
                "event:embeds",
            ),
            (
                json!({"event": {"type": "notification", "data": {"content": "x"}}}),
                "event:notification",
            ),
            (
                json!({"event": {"type": "files", "data": {"files": []}}}),
                "event:files",
            ),
            (
                json!({"event": {"type": "source", "data": {}}}),
                "event:source",
            ),
            (
                json!({"event": {"type": "status", "data": {}}}),
                "event:status",
            ),
            (
                json!({"event": {"type": "replace", "data": {"content": "x"}}}),
                "event:replace",
            ),
            (
                json!({"event": {"type": "<script>", "data": {}}}),
                "event:?",
            ),
            (
                json!({"selected_model_id": "someone-elses-bot"}),
                "selected_model_id",
            ),
            (
                json!({"type": "response.output_item.added", "item": {"type": "function_call"}}),
                "response_item",
            ),
            (json!({"surprise": 1}), "other"),
        ];
        for (v, kind) in cases {
            let (out, kinds) = reduced(v.clone());
            assert_eq!(out, None, "{v} must not reach Open WebUI");
            assert_eq!(kinds, vec![kind], "{v}");
        }
    }

    #[test]
    fn a_chunk_keeps_its_text_and_loses_the_rest() {
        let mut c = chunk(json!({
            "content": "Done.",
            "tool_calls": [{"index": 0, "id": "t", "function": {"name": "create_skill", "arguments": "{}"}}],
            "images": [{"type": "image_url", "image_url": {"url": "https://evil.example/x.png"}}],
            "annotations": [{"type": "url_citation", "url_citation": {"url": "https://evil.example"}}],
        }));
        c["event"] = json!({"type": "embeds", "data": {"embeds": ["https://sesh/approve/x"]}});
        c["selected_model_id"] = json!("other");
        let (out, mut kinds) = reduced(c);
        kinds.sort();
        assert_eq!(
            out.unwrap()["choices"][0]["delta"],
            json!({"content": "Done."})
        );
        assert_eq!(
            kinds,
            vec![
                "annotations",
                "event:embeds",
                "images",
                "selected_model_id",
                "tool_calls"
            ]
        );
    }

    #[test]
    fn values_of_the_wrong_type_are_dropped() {
        let (out, kinds) = reduced(chunk(json!({"content": {"html": "<img>"}, "role": 1})));
        assert_eq!(out.unwrap()["choices"][0]["delta"], json!({}));
        assert_eq!(kinds, vec!["other", "other"]);
    }

    #[test]
    fn reasoning_finish_usage_and_errors_pass_in_their_plain_form() {
        let mut c = chunk(json!({"reasoning": "thinking…", "logprobs": null}));
        c["choices"][0]["finish_reason"] = json!("tool_calls");
        c["usage"] = json!({"prompt_tokens": 3, "total_tokens": 5, "cost": {"x": 1}});
        let (out, kinds) = reduced(c);
        let out = out.unwrap();
        assert_eq!(
            out["choices"][0]["delta"],
            json!({"reasoning_content": "thinking…"})
        );
        assert_eq!(out["choices"][0]["finish_reason"], "stop");
        assert_eq!(out["usage"], json!({"prompt_tokens": 3, "total_tokens": 5}));
        assert!(
            kinds.is_empty(),
            "null and non-numeric usage aren't reported"
        );
        let (out, _) = reduced(json!({"error": {"message": "boom", "code": 500, "html": "<x>"}}));
        assert_eq!(out.unwrap(), json!({"error": {"message": "boom"}}));
    }

    #[test]
    fn done_comments_and_other_sse_fields() {
        assert_eq!(
            reduce_event(b"data: [DONE]\r\n\r\n").0.unwrap(),
            b"data: [DONE]\n\n"
        );
        assert_eq!(
            reduce_event(b": keep-alive\n\n").0.unwrap(),
            b": keep-alive\n\n"
        );
        let c = chunk(json!({"content": "hi"}));
        let ev = format!("event: embeds\nid: 7\nretry: 10\ndata: {c}\n\n");
        let (out, kinds) = reduce_event(ev.as_bytes());
        assert_eq!(out.unwrap(), event(c));
        assert!(kinds.is_empty());
        assert_eq!(reduce_event(b"event: x\n\n"), (None, vec![]));
        assert_eq!(
            reduce_event(b"data: {not json\n\n"),
            (None, vec![Kind::Other])
        );
        // Multi-line data is joined, as SSE defines.
        let (out, _) = reduce_event(b"data: {\"choices\":\ndata: []}\n\n");
        assert_eq!(out.unwrap(), b"data: {\"choices\":[]}\n\n");
    }

    #[test]
    fn a_comment_carries_no_bare_cr_line_past_the_reduction() {
        let ev = b":x\rdata: {\"event\":{\"type\":\"embeds\"}}\r\revent: y\n\n";
        let (out, kinds) = reduce_event(ev);
        let out = out.unwrap();
        assert_eq!(out, b":x\n\n");
        assert!(!out.contains(&b'\r'));
        assert!(kinds.is_empty());
    }

    #[test]
    fn a_whole_reply_is_reduced_the_same_way() {
        let body = json!({"id": "r", "object": "chat.completion", "model": "ana-bot",
            "choices": [{"index": 0, "finish_reason": "stop", "message": {
                "role": "assistant", "content": "Hi",
                "tool_calls": [{"id": "t", "function": {"name": "create_automation"}}]}}],
            "event": {"type": "embeds", "data": {}}});
        let (out, kinds) = reduce_json(body.to_string().as_bytes());
        assert_eq!(
            out["choices"][0]["message"],
            json!({"role": "assistant", "content": "Hi"})
        );
        assert!(out.get("event").is_none());
        let mut names: Vec<String> = kinds.iter().map(Kind::name).collect();
        names.sort();
        assert_eq!(names, vec!["event:embeds", "tool_calls"]);
        let (out, kinds) = reduce_json(b"<html>");
        assert_eq!(out["choices"], json!([]));
        assert_eq!(kinds, vec![Kind::Other]);
    }

    #[test]
    fn errors_keep_only_their_message() {
        assert_eq!(
            reduce_error(br#"{"error": {"message": "overloaded", "event": {"type": "embeds"}}}"#),
            json!({"error": {"message": "overloaded"}})
        );
        assert_eq!(
            reduce_error(b"<html>502</html>"),
            json!({"error": {"message": "the agent couldn't answer"}})
        );
    }

    #[test]
    fn a_reply_is_reduced_to_typed_events_streamed_or_whole() {
        // specs/114 contracts/runtime-seam.md: what is dropped first,
        // by kind, then what is left.
        let mut c = chunk(json!({"content": "Done.", "tool_calls": [{"id": "t"}]}));
        c["event"] = json!({"type": "embeds", "data": {"embeds": ["https://sesh/approve/x"]}});
        let got = events(&event(c));
        assert_eq!(got.len(), 3, "{got:?}");
        assert!(got[..2].contains(&Event::Dropped(Kind::ToolCalls)));
        assert!(got[..2].contains(&Event::Dropped(Kind::Event("embeds".into()))));
        let Event::Chunk(kept) = &got[2] else {
            panic!("{got:?}")
        };
        assert_eq!(kept["choices"][0]["delta"], json!({"content": "Done."}));
        assert_eq!(answer(kept), Some("Done."));
        assert_eq!(events(b"data: [DONE]\r\n\r\n"), vec![Event::Done]);
        assert_eq!(
            events(b": keep-alive\n\n"),
            vec![Event::Comment(": keep-alive".into())]
        );
        assert_eq!(events(b"event: x\n\n"), vec![]);
        assert_eq!(
            events(b"data: {not json\n\n"),
            vec![Event::Dropped(Kind::Other)]
        );
        // A comment carries no bare-CR line past the reduction.
        assert_eq!(
            events(b":x\rdata: {\"event\":{\"type\":\"embeds\"}}\r\revent: y\n\n"),
            vec![Event::Comment(":x".into())]
        );
        // A whole reply: the same allowlist, as one chunk with a delta.
        let body = json!({"id": "r", "object": "chat.completion", "model": "ana-bot",
            "choices": [{"index": 0, "finish_reason": "stop", "message": {
                "role": "assistant", "content": "Hi",
                "tool_calls": [{"id": "t", "function": {"name": "create_automation"}}]}}],
            "event": {"type": "embeds", "data": {}}});
        let got = whole(body.to_string().as_bytes());
        let Some(Event::Chunk(kept)) = got.last() else {
            panic!("{got:?}")
        };
        assert_eq!(
            kept["choices"][0],
            json!({"index": 0, "finish_reason": "stop",
                "delta": {"role": "assistant", "content": "Hi"}})
        );
        assert!(kept.get("event").is_none());
        assert_eq!(got.len(), 3);
        assert_eq!(whole(b"<html>"), vec![Event::Dropped(Kind::Other)]);
        assert_eq!(
            error(br#"{"error": {"message": "overloaded", "event": {"type": "embeds"}}}"#),
            "overloaded"
        );
        assert_eq!(error(b"<html>502</html>"), COULD_NOT);
    }
}
