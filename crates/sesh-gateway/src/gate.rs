//! `sesh-gateway gate <port> <host:port>` (specs/085, ADR 0081): the
//! router's door for Open WebUI.
//!
//! Open WebUI's own model (`agent-main`) goes to the router directly, not
//! through the chat relay, so a message part that names a picture, a
//! sound, a video or a file by a web address would reach the inference
//! server, and a server that fetches such things itself (vLLM, llama.cpp)
//! would reach that address: a way out that skips the gateway (#199,
//! threat model F23). Open WebUI turns the pictures a person attaches into
//! `data:` URLs, and keeps a web address only when it can't fetch it,
//! which it never can (it has no way out).
//!
//! The gate stands between Open WebUI and the router. It reads each
//! request's JSON body and refuses (400, before anything is sent on) one
//! that names any media by an address other than a `data:` URL; it
//! refuses a body that isn't JSON (415). Anything else goes to the one
//! `host:port` it was started with, with only the key, the body's type
//! and what it accepts as headers, and the reply comes back as it came.
//! It reads no setting, holds no secret and keeps nothing.

use std::time::Duration;

use axum::Router;
use axum::body::Body;
use axum::extract::{Request, State};
use axum::http::{HeaderMap, HeaderValue, Method, StatusCode, header};
use axum::response::{IntoResponse, Response};
use serde_json::{Value, json};
use tokio::net::TcpListener;

/// The largest body it reads: a few pictures, inline.
pub const MAX_BODY: usize = 64 * 1024 * 1024;

/// How long the router has to start answering.
pub const CONNECT_TIMEOUT: Duration = Duration::from_secs(10);

/// The keys whose value names media the inference server may fetch: a
/// string, or an object with a `url`.
const MEDIA_KEYS: &[&str] = &["image_url", "video_url", "audio_url", "file_url"];

/// The request headers sent on; no other (no cookie, no Open WebUI's own).
const SENT_ON: &[header::HeaderName] =
    &[header::AUTHORIZATION, header::CONTENT_TYPE, header::ACCEPT];

/// What a gate was started with.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Route {
    /// The port it listens on, on every address of its container.
    pub port: u16,
    /// The router: a Compose service's name and port.
    pub target: String,
}

/// The arguments after `gate`: exactly a port and a `host:port`.
pub fn parse(args: &[String]) -> Result<Route, String> {
    match crate::forward::parse(args) {
        Ok(r) => Ok(Route {
            port: r.port,
            target: r.target,
        }),
        Err(e) if e.starts_with("usage") => {
            Err("usage: sesh-gateway gate <port> <host:port>".into())
        }
        Err(e) => Err(e),
    }
}

/// Whether `url` is carried in the message itself.
fn inline(url: &str) -> bool {
    url.trim_start()
        .get(..5)
        .is_some_and(|s| s.eq_ignore_ascii_case("data:"))
}

/// The first address in `v` that names media by something other than a
/// `data:` URL, anywhere in the body: under a media key (OpenAI's,
/// vLLM's), or as a `{"type": "url", "url": ...}` source.
pub fn remote_media(v: &Value) -> Option<String> {
    match v {
        Value::Array(items) => items.iter().find_map(remote_media),
        Value::Object(o) => {
            for key in MEDIA_KEYS {
                let url = match o.get(*key) {
                    None | Some(Value::Null) => continue,
                    Some(Value::String(s)) => Some(s.as_str()),
                    Some(Value::Object(m)) => m.get("url").and_then(Value::as_str),
                    Some(_) => None,
                };
                match url {
                    Some(u) if inline(u) => {}
                    Some(u) => return Some(u.to_string()),
                    // A media part whose address isn't a plain string.
                    None => return Some(format!("{key} with no address")),
                }
            }
            if o.get("type").and_then(Value::as_str) == Some("url")
                && let Some(u) = o.get("url").and_then(Value::as_str)
                && !inline(u)
            {
                return Some(u.to_string());
            }
            o.values().find_map(remote_media)
        }
        _ => None,
    }
}

fn refuse(status: StatusCode, message: &str) -> Response {
    (
        status,
        axum::Json(json!({"error": {"message": message, "type": "invalid_request_error"}})),
    )
        .into_response()
}

struct Gate {
    client: reqwest::Client,
    target: String,
}

/// Listens on `route.port` (IPv4: sesh's networks have no IPv6) and gates
/// until the process ends.
pub async fn run(route: Route) -> std::io::Result<()> {
    let listener = TcpListener::bind(("0.0.0.0", route.port)).await?;
    eprintln!("sesh-gateway gate: :{} to {}", route.port, route.target);
    serve(listener, route.target).await
}

/// Gates each request `listener` accepts on its way to `target`.
pub async fn serve(listener: TcpListener, target: String) -> std::io::Result<()> {
    let client = reqwest::Client::builder()
        .no_proxy()
        .redirect(reqwest::redirect::Policy::none())
        .connect_timeout(CONNECT_TIMEOUT)
        .build()
        .map_err(std::io::Error::other)?;
    let gate = std::sync::Arc::new(Gate { client, target });
    let app = Router::new().fallback(pass).with_state(gate);
    axum::serve(listener, app).await
}

async fn pass(State(gate): State<std::sync::Arc<Gate>>, req: Request) -> Response {
    let (parts, body) = req.into_parts();
    let Ok(body) = axum::body::to_bytes(body, MAX_BODY).await else {
        return refuse(StatusCode::PAYLOAD_TOO_LARGE, "the request is too large");
    };
    if !body.is_empty() {
        let Ok(v) = serde_json::from_slice::<Value>(&body) else {
            return refuse(
                StatusCode::UNSUPPORTED_MEDIA_TYPE,
                "the router takes JSON only here",
            );
        };
        if remote_media(&v).is_some() {
            // The address is not echoed: it may be what was being sent out.
            return refuse(
                StatusCode::BAD_REQUEST,
                "a picture, sound, video or file must be sent inline, not by its address",
            );
        }
    } else if !matches!(parts.method, Method::GET | Method::HEAD) {
        return refuse(StatusCode::BAD_REQUEST, "a request with no body");
    }
    let path = parts
        .uri
        .path_and_query()
        .map(|p| p.as_str())
        .unwrap_or("/");
    let mut headers = HeaderMap::new();
    for name in SENT_ON {
        if let Some(v) = parts.headers.get(name) {
            headers.insert(name.clone(), v.clone());
        }
    }
    let sent = gate
        .client
        .request(parts.method, format!("http://{}{path}", gate.target))
        .headers(headers)
        .body(body)
        .send()
        .await;
    let Ok(answer) = sent else {
        return refuse(StatusCode::BAD_GATEWAY, "the router didn't answer");
    };
    let mut out = Response::builder().status(answer.status());
    for name in [header::CONTENT_TYPE, header::CACHE_CONTROL] {
        if let Some(v) = answer.headers().get(&name) {
            out = out.header(name, v.clone());
        }
    }
    out.header(
        header::X_CONTENT_TYPE_OPTIONS,
        HeaderValue::from_static("nosniff"),
    )
    .body(Body::from_stream(answer.bytes_stream()))
    .unwrap_or_else(|_| refuse(StatusCode::BAD_GATEWAY, "the router's answer"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::{Arc, Mutex};

    fn args(a: &[&str]) -> Vec<String> {
        a.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn it_takes_exactly_a_port_and_the_router() {
        assert_eq!(
            parse(&args(&["4000", "litellm:4000"])),
            Ok(Route {
                port: 4000,
                target: "litellm:4000".into()
            })
        );
        assert!(parse(&args(&[])).unwrap_err().contains("gate"));
        for bad in [&["4000"][..], &["4000", "http://litellm:4000"][..]] {
            assert!(parse(&args(bad)).is_err(), "{bad:?}");
        }
    }

    #[test]
    fn only_inline_media_passes() {
        let ok = [
            json!({"messages": [{"role": "user", "content": "hi"}]}),
            json!({"messages": [{"role": "user", "content": [
                {"type": "text", "text": "what is this? https://example.org/x.png"},
                {"type": "image_url", "image_url": {"url": "data:image/png;base64,AAAA"}},
                {"type": "input_image", "image_url": "DATA:image/png;base64,AAAA"}
            ]}]}),
            json!({"model": "agent-main", "image_url": null}),
        ];
        for v in ok {
            assert_eq!(remote_media(&v), None, "{v}");
        }
        let bad = [
            json!({"messages": [{"role": "user", "content": [
                {"type": "image_url", "image_url": {"url": "https://evil.example/x.png"}}]}]}),
            json!({"input": [{"content": [{"type": "input_image", "image_url": "http://10.0.0.5/a"}]}]}),
            json!({"messages": [{"content": [{"type": "video_url", "video_url": {"url": "https://e/v"}}]}]}),
            json!({"messages": [{"content": [{"type": "audio_url", "audio_url": {"url": "ftp://e/a"}}]}]}),
            json!({"input": [{"content": [{"type": "input_file", "file_url": "https://e/f.pdf"}]}]}),
            json!({"messages": [{"content": [{"type": "image", "source": {"type": "url", "url": "https://e/i"}}]}]}),
            json!({"messages": [{"content": [{"type": "image_url", "image_url": {"url": " https://e/i"}}]}]}),
            json!({"messages": [{"content": [{"type": "image_url", "image_url": {}}]}]}),
            json!({"messages": [{"content": [{"type": "image_url", "image_url": 7}]}]}),
            json!({"a": {"b": [{"c": {"image_url": "//evil.example/x"}}]}}),
        ];
        for v in bad {
            assert!(remote_media(&v).is_some(), "{v}");
        }
    }

    /// What reached the router: each request's path, headers and body.
    type Seen = Arc<Mutex<Vec<(String, HeaderMap, Vec<u8>)>>>;

    /// A router that records what reached it and answers in two pieces.
    async fn router(seen: Seen) -> String {
        let l = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let at = l.local_addr().unwrap().to_string();
        let app = Router::new().fallback(move |req: Request| {
            let seen = seen.clone();
            async move {
                let (p, b) = req.into_parts();
                let b = axum::body::to_bytes(b, usize::MAX).await.unwrap();
                seen.lock()
                    .unwrap()
                    .push((p.uri.to_string(), p.headers, b.to_vec()));
                let chunks = futures_util::stream::iter(vec![
                    Ok::<_, std::io::Error>("data: one\n\n"),
                    Ok("data: [DONE]\n\n"),
                ]);
                Response::builder()
                    .status(201)
                    .header("content-type", "text/event-stream")
                    .header("set-cookie", "x=y")
                    .body(Body::from_stream(chunks))
                    .unwrap()
            }
        });
        tokio::spawn(async move { axum::serve(l, app).await.unwrap() });
        at
    }

    async fn gate(target: String) -> String {
        let l = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let at = l.local_addr().unwrap().to_string();
        tokio::spawn(async move { serve(l, target).await.unwrap() });
        at
    }

    #[tokio::test]
    async fn a_remote_picture_never_reaches_the_router() {
        let seen = Arc::new(Mutex::new(vec![]));
        let at = gate(router(seen.clone()).await).await;
        let c = reqwest::Client::builder().no_proxy().build().unwrap();
        let url = format!("http://{at}/v1/chat/completions?x=1");

        // Inline: sent on, with only the key and the body's type, and the
        // answer streamed back as it came, without the router's cookie.
        let body = json!({"model": "agent-main", "stream": true, "messages": [{"role": "user", "content": [
            {"type": "image_url", "image_url": {"url": "data:image/png;base64,AAAA"}}]}]});
        let r = c
            .post(&url)
            .header("authorization", "Bearer k")
            .header("cookie", "token=secret")
            .header("x-openwebui-user-id", "u1")
            .json(&body)
            .send()
            .await
            .unwrap();
        assert_eq!(r.status(), 201);
        assert!(r.headers().get("set-cookie").is_none());
        assert_eq!(r.headers()["content-type"], "text/event-stream");
        assert_eq!(r.text().await.unwrap(), "data: one\n\ndata: [DONE]\n\n");
        {
            let s = seen.lock().unwrap();
            let (path, headers, got) = &s[0];
            assert_eq!(path, "/v1/chat/completions?x=1");
            assert_eq!(headers["authorization"], "Bearer k");
            assert!(headers.get("cookie").is_none());
            assert!(headers.get("x-openwebui-user-id").is_none());
            assert_eq!(serde_json::from_slice::<Value>(got).unwrap(), body);
        }

        // By its address: refused, the address not echoed, nothing sent on.
        let r = c
            .post(&url)
            .json(&json!({"messages": [{"role": "user", "content": [
                {"type": "image_url", "image_url": {"url": "https://evil.example/leak?d=secret"}}]}]}))
            .send()
            .await
            .unwrap();
        assert_eq!(r.status(), 400);
        assert!(!r.text().await.unwrap().contains("evil.example"));
        // Not JSON: refused.
        let r = c
            .post(&url)
            .body("image_url=https://e/x")
            .send()
            .await
            .unwrap();
        assert_eq!(r.status(), 415);
        // A body-less POST: refused.
        let r = c.post(&url).send().await.unwrap();
        assert_eq!(r.status(), 400);
        assert_eq!(
            seen.lock().unwrap().len(),
            1,
            "nothing else reached the router"
        );

        // A listing goes through.
        let r = c
            .get(format!("http://{at}/v1/models"))
            .send()
            .await
            .unwrap();
        assert_eq!(r.status(), 201);
        assert_eq!(seen.lock().unwrap().len(), 2);
    }
}
