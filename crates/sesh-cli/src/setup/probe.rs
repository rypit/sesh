//! What `sesh setup` asks the inference server itself (specs/048, ADR
//! 0049 d2): its models and the embedding model's vector size, by the
//! OpenAI-compatible API only (`GET /models`, `POST /embeddings`). The
//! CLI's only module that reaches the inference server; no engine's own
//! endpoint is called (principle IX). What the server says is text from
//! outside: ids are filtered, figures bounded (ADR 0049 d5).

use crate::host::http::Http;
use serde_json::{Value, json};

/// One model the server lists.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Model {
    pub id: String,
    /// The context limit the list carries for it, if it carries one
    /// under a field setup knows: an answer to offer, never to assume.
    pub context: Option<u32>,
}

/// What the model list answered.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Listed {
    /// The models, possibly none.
    Models(Vec<Model>),
    /// 401 or 403: the server wants a key.
    WantsKey,
    /// It can't be asked, and why (never the reply's body).
    Failed(String),
}

/// The fields of a model's entry that hold the limit it is served with
/// (FR-006). llama.cpp's `meta.n_ctx_train` describes training, not
/// serving, and is not read.
pub const CONTEXT_FIELDS: [&str; 4] = [
    "max_model_len",
    "context_length",
    "context_window",
    "max_context_length",
];

/// The bounds `sesh.toml` puts on a context limit (specs/029 FR-001).
pub const CONTEXT_RANGE: std::ops::RangeInclusive<u64> = 256..=4_000_000;
/// A vector size setup takes from a reply.
pub const DIMENSIONS_RANGE: std::ops::RangeInclusive<usize> = 1..=65_536;

const MAX_ID_BYTES: usize = 200;
const MAX_MODELS: usize = 500;

/// The word embedded to measure a vector: nothing of the household's.
pub const PROBE_WORD: &str = "sesh";

fn listable(id: &str) -> bool {
    !id.is_empty() && id.len() <= MAX_ID_BYTES && !id.chars().any(char::is_control)
}

fn context_hint(entry: &Value) -> Option<u32> {
    CONTEXT_FIELDS
        .iter()
        .filter_map(|f| entry[*f].as_u64())
        .find(|n| CONTEXT_RANGE.contains(n))
        .and_then(|n| u32::try_from(n).ok())
}

/// The server's models, as `GET <base>/models` lists them.
pub fn models(http: &dyn Http, base: &str, key: Option<&str>) -> Listed {
    let url = format!("{}/models", base.trim_end_matches('/'));
    let reply = match http.get(&url, key) {
        Ok(r) => r,
        Err(e) => return Listed::Failed(format!("{url} can't be reached ({e})")),
    };
    match reply.status {
        200 => {}
        401 | 403 => return Listed::WantsKey,
        s => return Listed::Failed(format!("{url} answered {s}")),
    }
    let Some(list) = reply.body["data"].as_array() else {
        return Listed::Failed(format!(
            "{url} didn't answer with a model list; is this the server's OpenAI-compatible address (it usually ends in /v1)?"
        ));
    };
    let mut out: Vec<Model> = vec![];
    for entry in list.iter().take(MAX_MODELS) {
        let Some(id) = entry["id"].as_str().filter(|id| listable(id)) else {
            continue;
        };
        if out.iter().all(|m| m.id != id) {
            out.push(Model {
                id: id.to_string(),
                context: context_hint(entry),
            });
        }
    }
    Listed::Models(out)
}

/// The embedding model's vector size: the length of one embedding of
/// [`PROBE_WORD`]. `Err` says why it couldn't be measured.
pub fn vector_size(
    http: &dyn Http,
    base: &str,
    key: Option<&str>,
    model: &str,
) -> Result<u32, String> {
    let url = format!("{}/embeddings", base.trim_end_matches('/'));
    let body = json!({"model": model, "input": PROBE_WORD});
    let reply = http
        .post(&url, key, &body)
        .map_err(|e| format!("{url} can't be reached ({e})"))?;
    if reply.status != 200 {
        return Err(format!("{url} answered {}", reply.status));
    }
    let n = reply.body["data"][0]["embedding"]
        .as_array()
        .map(Vec::len)
        .unwrap_or(0);
    if !DIMENSIONS_RANGE.contains(&n) {
        return Err(format!("{url} answered without a vector"));
    }
    Ok(n as u32)
}

/// The stack's name for the machine it runs on (`deploy/compose.yaml`
/// gives it to the router).
pub const HOST_FROM_STACK: &str = "host.docker.internal";

/// `url` with its host replaced, when `swap` names another for it.
fn with_host(url: &str, swap: impl Fn(&str) -> Option<&'static str>) -> String {
    let (scheme, rest) = match url.split_once("://") {
        Some((s, r)) => (Some(s), r),
        None => (None, url),
    };
    let end = rest.find(['/', '?', '#']).unwrap_or(rest.len());
    let (authority, path) = rest.split_at(end);
    let (host, port) = if authority.starts_with('[') {
        match authority.find(']') {
            Some(i) => authority.split_at(i + 1),
            None => (authority, ""),
        }
    } else {
        match authority.rfind(':') {
            Some(i) => authority.split_at(i),
            None => (authority, ""),
        }
    };
    let Some(new) = swap(host) else {
        return url.to_string();
    };
    match scheme {
        Some(s) => format!("{s}://{new}{port}{path}"),
        None => format!("{new}{port}{path}"),
    }
}

/// The address as the CLI, on the host, reaches it (ADR 0049 d7).
pub fn for_host(url: &str) -> String {
    with_host(url, |h| (h == HOST_FROM_STACK).then_some("localhost"))
}

/// Whether `url` names this machine: a loopback address, `localhost`, or
/// the stack's name for the host (specs/068). Anything else is reached
/// over a network, where others can reach it too.
pub fn on_this_machine(url: &str) -> bool {
    let local = std::cell::Cell::new(false);
    with_host(url, |h| {
        let bare = h.trim_start_matches('[').trim_end_matches(']');
        local.set(
            h.eq_ignore_ascii_case("localhost")
                || h.eq_ignore_ascii_case(HOST_FROM_STACK)
                || bare
                    .parse::<std::net::IpAddr>()
                    .is_ok_and(|ip| ip.is_loopback()),
        );
        None
    });
    local.get()
}

/// The address as the stack's router, in a container, reaches it.
pub fn for_stack(url: &str) -> String {
    with_host(url, |h| {
        (h == "localhost" || h == "[::1]" || h.starts_with("127.")).then_some(HOST_FROM_STACK)
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::host::fake::FakeHttp;
    use crate::host::http::Reply;

    #[test]
    fn only_loopback_and_the_stacks_name_for_the_host_are_this_machine() {
        // specs/068.
        for url in [
            "http://localhost:11434/v1",
            "http://127.0.0.1:8080/v1",
            "http://127.0.0.2/v1",
            "http://[::1]:8000/v1",
            "http://host.docker.internal:8000/v1",
            "https://LOCALHOST/v1",
        ] {
            assert!(on_this_machine(url), "{url}");
        }
        for url in [
            "http://192.168.1.20:11434/v1",
            "http://10.0.0.5/v1",
            "https://box.tail1.ts.net/v1",
            "http://127.evil.example/v1",
            "http://localhost.example/v1",
            "http://0.0.0.0:8000/v1",
        ] {
            assert!(!on_this_machine(url), "{url}");
        }
    }

    struct Down;
    impl Http for Down {
        fn get(&self, _: &str, _: Option<&str>) -> anyhow::Result<Reply> {
            anyhow::bail!("connection refused")
        }
        fn post(&self, _: &str, _: Option<&str>, _: &Value) -> anyhow::Result<Reply> {
            anyhow::bail!("connection refused")
        }
    }

    #[test]
    fn the_model_list_is_read_with_the_limits_it_carries() {
        // specs/048 FR-005, FR-006.
        let http = FakeHttp::new(|_, url, _| {
            assert_eq!(url, "http://srv:8080/v1/models");
            (
                200,
                json!({"object": "list", "data": [
                    {"id": "qwen3", "max_model_len": 32768},
                    {"id": "bge-m3", "context_length": 8192},
                    {"id": "glm", "context_window": 131072},
                    {"id": "lms", "max_context_length": 4096},
                    {"id": "llama", "meta": {"n_ctx_train": 40960}},
                    {"id": "tiny", "context_length": 8},
                    {"id": "huge", "context_length": 40000000000u64},
                    {"id": "qwen3"},
                    {"id": "evil\u{1b}[2J"},
                    {"id": "x".repeat(201)},
                    {"id": ""},
                    {"name": "no id"},
                ]}),
            )
        });
        let Listed::Models(m) = models(&http, "http://srv:8080/v1/", None) else {
            panic!("not listed");
        };
        let got: Vec<(&str, Option<u32>)> = m.iter().map(|m| (m.id.as_str(), m.context)).collect();
        assert_eq!(
            got,
            [
                ("qwen3", Some(32768)),
                ("bge-m3", Some(8192)),
                ("glm", Some(131072)),
                ("lms", Some(4096)),
                ("llama", None),
                ("tiny", None),
                ("huge", None),
            ]
        );
    }

    #[test]
    fn a_server_that_cant_list_says_why() {
        let status = |s: u16, body: Value| {
            let http = FakeHttp::new(move |_, _, _| (s, body.clone()));
            models(&http, "http://srv/v1", None)
        };
        assert_eq!(status(401, json!({})), Listed::WantsKey);
        assert_eq!(status(403, json!({})), Listed::WantsKey);
        // The reply's body is never repeated.
        let Listed::Failed(why) = status(500, json!({"error": "BODY"})) else {
            panic!()
        };
        assert!(
            why.contains("answered 500") && !why.contains("BODY"),
            "{why}"
        );
        let Listed::Failed(why) = status(200, json!("<html>")) else {
            panic!()
        };
        assert!(why.contains("/v1"), "{why}");
        let Listed::Failed(why) = models(&Down, "http://srv/v1", None) else {
            panic!()
        };
        assert!(why.contains("can't be reached"), "{why}");
        assert_eq!(
            status(200, json!({"data": []})),
            Listed::Models(vec![]),
            "an empty list is a list"
        );
    }

    #[test]
    fn the_vector_size_is_one_embeddings_length() {
        let http = FakeHttp::new(|method, url, body| {
            assert_eq!((method, url), ("POST", "http://srv/v1/embeddings"));
            assert_eq!(body.unwrap(), &json!({"model": "bge-m3", "input": "sesh"}));
            (200, json!({"data": [{"embedding": vec![0.5; 1024]}]}))
        });
        assert_eq!(
            vector_size(&http, "http://srv/v1", None, "bge-m3"),
            Ok(1024)
        );
        let none = FakeHttp::new(|_, _, _| (200, json!({"data": [{"embedding": []}]})));
        assert!(vector_size(&none, "http://srv/v1", None, "m").is_err());
        let refused = FakeHttp::new(|_, _, _| (404, json!({"error": "BODY"})));
        let why = vector_size(&refused, "http://srv/v1", None, "m").unwrap_err();
        assert!(why.contains("404") && !why.contains("BODY"), "{why}");
        assert!(vector_size(&Down, "http://srv/v1", None, "m").is_err());
    }

    #[test]
    fn this_machines_address_is_translated_each_way() {
        // ADR 0049 d7.
        for (typed, stack) in [
            (
                "http://localhost:11434/v1",
                "http://host.docker.internal:11434/v1",
            ),
            (
                "http://127.0.0.1:8080/v1",
                "http://host.docker.internal:8080/v1",
            ),
            (
                "http://[::1]:8080/v1",
                "http://host.docker.internal:8080/v1",
            ),
            ("http://localhost/v1", "http://host.docker.internal/v1"),
            ("http://192.168.1.20:8080/v1", "http://192.168.1.20:8080/v1"),
            (
                "https://models.example.net/v1",
                "https://models.example.net/v1",
            ),
        ] {
            assert_eq!(for_stack(typed), stack);
        }
        assert_eq!(
            for_host("http://host.docker.internal:11434/v1"),
            "http://localhost:11434/v1"
        );
        assert_eq!(for_host("http://srv:1/v1"), "http://srv:1/v1");
        // A path that names localhost is left alone.
        assert_eq!(for_stack("http://srv/localhost"), "http://srv/localhost");
    }
}
