//! `sesh-gateway app <port> <host:port> <cards' origins>` (specs/123,
//! ADR 0117): the chat app's server, in a container of its own.
//!
//! It serves the page's files, embedded here at build time from `app/`
//! (a fixed table a test checks against the folder), and forwards every
//! request under `/api/`, and the operator's stylesheet, to the gateway's
//! chat listener, so the page, its sign-in and its API are one origin. It
//! reads no setting, holds no secret and keeps nothing. The client's
//! address goes on in `X-Sesh-Client` (for the sign-in's slow-down), and
//! any such header the client sent is dropped.

use std::net::SocketAddr;
use std::time::Duration;

use axum::body::Body;
use axum::extract::{ConnectInfo, Request, State};
use axum::http::{HeaderMap, HeaderName, HeaderValue, Method, StatusCode, header};
use axum::response::{IntoResponse, Response};
use sha2::{Digest, Sha256};

/// One file of the page: its path under `app/` and its bytes.
pub struct File {
    pub path: &'static str,
    pub bytes: &'static [u8],
}

macro_rules! files {
    ($($p:literal),* $(,)?) => {
        &[$(File { path: $p, bytes: include_bytes!(concat!("../../../app/", $p)) }),*]
    };
}

/// Every file of the page, and no other: `app/test/` is never served.
pub static FILES: &[File] = files![
    "icons/sesh-180.png",
    "icons/sesh-192.png",
    "icons/sesh-512.png",
    "index.html",
    "js/account.js",
    "js/api.js",
    "js/chat.js",
    "js/frames.js",
    "js/list.js",
    "js/main.js",
    "js/markdown.js",
    "js/signin.js",
    "js/stream.js",
    "js/times.js",
    "manifest.webmanifest",
    "style.css",
];

/// The header that carries the client's address to the gateway.
pub const CLIENT: &str = "x-sesh-client";

/// How long a request waits to reach the gateway.
pub const CONNECT_TIMEOUT: Duration = Duration::from_secs(10);

/// What the chat app's server was started with.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Route {
    /// The port it listens on, on every address of its container.
    pub port: u16,
    /// The gateway's chat listener: a Compose service's name and port.
    pub target: String,
    /// The origins cards are served from, which the page may frame.
    pub cards: Vec<String>,
}

/// Whether `o` is an origin: `http` or `https`, a host of letters,
/// digits, dots and hyphens, an optional port, nothing after.
fn is_origin(o: &str) -> bool {
    let Some(rest) = o
        .strip_prefix("https://")
        .or_else(|| o.strip_prefix("http://"))
    else {
        return false;
    };
    let (host, port) = match rest.rsplit_once(':') {
        Some((h, p)) => (h, Some(p)),
        None => (rest, None),
    };
    !host.is_empty()
        && host
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '.')
        && port.is_none_or(|p| p.parse::<u16>().is_ok_and(|p| p != 0))
}

/// The arguments after `app`: a port, a `host:port` and the cards'
/// origins, separated by spaces, in one argument.
pub fn parse(args: &[String]) -> Result<Route, String> {
    let [port, target, cards] = args else {
        return Err("usage: sesh-gateway app <port> <host:port> <cards' origins>".into());
    };
    let forward = crate::forward::parse(&[port.clone(), target.clone()])?;
    let cards: Vec<String> = cards.split_whitespace().map(str::to_string).collect();
    if cards.is_empty() {
        return Err("no origin for the cards".into());
    }
    if let Some(bad) = cards.iter().find(|o| !is_origin(o)) {
        return Err(format!("{bad:?} isn't an origin"));
    }
    Ok(Route {
        port: forward.port,
        target: forward.target,
        cards,
    })
}

/// Listens on `route.port` and serves until the process ends.
pub async fn run(route: Route) -> std::io::Result<()> {
    let listener = tokio::net::TcpListener::bind(("0.0.0.0", route.port)).await?;
    eprintln!("sesh-gateway app: :{} to {}", route.port, route.target);
    serve(listener, route).await
}

struct Site {
    target: String,
    csp: HeaderValue,
    client: reqwest::Client,
}

/// Serves the page and forwards `/api/` on `listener`.
pub async fn serve(listener: tokio::net::TcpListener, route: Route) -> std::io::Result<()> {
    let csp = format!(
        "default-src 'self'; script-src 'self'; style-src 'self'; \
         img-src 'self' data: blob:; connect-src 'self'; frame-src {}; \
         frame-ancestors 'none'; base-uri 'none'; form-action 'self'",
        route.cards.join(" ")
    );
    let client = reqwest::Client::builder()
        .no_proxy()
        .redirect(reqwest::redirect::Policy::none())
        .connect_timeout(CONNECT_TIMEOUT)
        .build()
        .map_err(std::io::Error::other)?;
    let site = std::sync::Arc::new(Site {
        target: route.target,
        csp: HeaderValue::from_str(&csp).map_err(std::io::Error::other)?,
        client,
    });
    let app = axum::Router::new().fallback(handle).with_state(site);
    axum::serve(
        listener,
        app.into_make_service_with_connect_info::<SocketAddr>(),
    )
    .await
}

/// The headers every answer carries, the page's and the API's alike.
fn page_headers(site: &Site, h: &mut HeaderMap) {
    // A policy the gateway set (a sent file's sandbox) is kept.
    h.entry(header::CONTENT_SECURITY_POLICY)
        .or_insert_with(|| site.csp.clone());
    h.insert(
        header::X_CONTENT_TYPE_OPTIONS,
        HeaderValue::from_static("nosniff"),
    );
    h.insert(
        header::REFERRER_POLICY,
        HeaderValue::from_static("no-referrer"),
    );
}

async fn handle(
    State(site): State<std::sync::Arc<Site>>,
    ConnectInfo(peer): ConnectInfo<SocketAddr>,
    req: Request,
) -> Response {
    let path = req.uri().path();
    let mut resp = if path.starts_with("/api/") || path == "/theme.css" {
        forward(&site, peer, req).await
    } else {
        file(&req)
    };
    page_headers(&site, resp.headers_mut());
    resp
}

/// What a path names in the table: the page for `/` and `/first`.
fn named(path: &str) -> Option<&'static File> {
    let p = match path {
        "/" | "/first" => "index.html",
        p => p.strip_prefix('/')?,
    };
    FILES.iter().find(|f| f.path == p)
}

fn kind(path: &str) -> &'static str {
    match path.rsplit_once('.').map(|(_, e)| e) {
        Some("html") => "text/html; charset=utf-8",
        Some("js") => "text/javascript; charset=utf-8",
        Some("css") => "text/css; charset=utf-8",
        Some("webmanifest") => "application/manifest+json",
        Some("png") => "image/png",
        _ => "application/octet-stream",
    }
}

fn etag(bytes: &[u8]) -> String {
    let d = Sha256::digest(bytes);
    let hex: String = d.iter().take(16).map(|b| format!("{b:02x}")).collect();
    format!("\"{hex}\"")
}

fn file(req: &Request) -> Response {
    let Some(f) = named(req.uri().path()) else {
        return StatusCode::NOT_FOUND.into_response();
    };
    if req.method() != Method::GET && req.method() != Method::HEAD {
        return StatusCode::METHOD_NOT_ALLOWED.into_response();
    }
    let tag = etag(f.bytes);
    let same = req
        .headers()
        .get(header::IF_NONE_MATCH)
        .and_then(|v| v.to_str().ok())
        .is_some_and(|v| v.split(',').any(|t| t.trim() == tag));
    let mut h = HeaderMap::new();
    h.insert(header::CACHE_CONTROL, HeaderValue::from_static("no-cache"));
    if let Ok(v) = HeaderValue::from_str(&tag) {
        h.insert(header::ETAG, v);
    }
    if same {
        return (StatusCode::NOT_MODIFIED, h).into_response();
    }
    h.insert(header::CONTENT_TYPE, HeaderValue::from_static(kind(f.path)));
    (StatusCode::OK, h, f.bytes).into_response()
}

/// Headers that belong to one connection and are never passed on.
fn hop(name: &HeaderName) -> bool {
    matches!(
        name.as_str(),
        "connection"
            | "keep-alive"
            | "proxy-authenticate"
            | "proxy-authorization"
            | "proxy-connection"
            | "te"
            | "trailer"
            | "transfer-encoding"
            | "upgrade"
            | "host"
            | "content-length"
            | CLIENT
    )
}

async fn forward(site: &Site, peer: SocketAddr, req: Request) -> Response {
    let (parts, body) = req.into_parts();
    let pq = parts
        .uri
        .path_and_query()
        .map(|p| p.as_str())
        .unwrap_or("/");
    let url = format!("http://{}{pq}", site.target);
    let mut headers = reqwest::header::HeaderMap::new();
    for (k, v) in &parts.headers {
        if !hop(k) {
            headers.append(k.clone(), v.clone());
        }
    }
    if let Ok(v) = HeaderValue::from_str(&peer.ip().to_string()) {
        headers.insert(HeaderName::from_static(CLIENT), v);
    }
    let sent = site
        .client
        .request(parts.method, url)
        .headers(headers)
        .body(reqwest::Body::wrap_stream(body.into_data_stream()))
        .send()
        .await;
    let Ok(back) = sent else {
        return StatusCode::BAD_GATEWAY.into_response();
    };
    let mut out = Response::builder().status(back.status());
    if let Some(h) = out.headers_mut() {
        for (k, v) in back.headers() {
            if !hop(k) {
                h.append(k.clone(), v.clone());
            }
        }
    }
    out.body(Body::from_stream(back.bytes_stream()))
        .unwrap_or_else(|_| StatusCode::BAD_GATEWAY.into_response())
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::routing::any;
    use std::collections::BTreeSet;
    use std::path::Path;

    fn args(a: &[&str]) -> Vec<String> {
        a.iter().map(|s| s.to_string()).collect()
    }

    /// Every file under `app/` but its tests, by its path there.
    fn on_disk() -> BTreeSet<String> {
        fn walk(root: &Path, dir: &Path, out: &mut BTreeSet<String>) {
            for e in std::fs::read_dir(dir).unwrap() {
                let p = e.unwrap().path();
                let rel = p
                    .strip_prefix(root)
                    .unwrap()
                    .to_string_lossy()
                    .replace('\\', "/");
                if rel == "test" {
                    continue;
                }
                if p.is_dir() {
                    walk(root, &p, out);
                } else {
                    out.insert(rel);
                }
            }
        }
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../app");
        let mut out = BTreeSet::new();
        walk(&root, &root, &mut out);
        out
    }

    #[test]
    fn the_table_holds_every_file_of_the_page_and_no_other() {
        let table: BTreeSet<String> = FILES.iter().map(|f| f.path.to_string()).collect();
        assert_eq!(table, on_disk(), "app/ and FILES differ");
        assert!(!table.iter().any(|p| p.starts_with("test/")));
        for f in FILES {
            let disk = std::fs::read(
                Path::new(env!("CARGO_MANIFEST_DIR"))
                    .join("../../app")
                    .join(f.path),
            )
            .unwrap();
            assert_eq!(disk, f.bytes, "{} is the file's bytes", f.path);
        }
    }

    #[test]
    fn it_takes_a_port_one_place_and_the_cards_origins() {
        let r = parse(&args(&[
            "8080",
            "gateway:7003",
            "http://127.0.0.1:7002 https://box.ts.net:7002",
        ]))
        .unwrap();
        assert_eq!(r.port, 8080);
        assert_eq!(r.target, "gateway:7003");
        assert_eq!(
            r.cards,
            vec!["http://127.0.0.1:7002", "https://box.ts.net:7002"]
        );
        for bad in [
            &["8080"][..],
            &["8080", "gateway:7003"][..],
            &["0", "gateway:7003", "http://127.0.0.1:7002"][..],
            &["8080", "gateway", "http://127.0.0.1:7002"][..],
            &["8080", "gateway:7003", "127.0.0.1:7002"][..],
            &["8080", "gateway:7003", "http://127.0.0.1:7002/c"][..],
            &["8080", "gateway:7003", "http://a b"][..],
            &["8080", "gateway:7003", "'unsafe-inline'"][..],
            &["8080", "gateway:7003", "javascript:x"][..],
        ] {
            assert!(parse(&args(bad)).is_err(), "{bad:?}");
        }
    }

    async fn start(target: String) -> String {
        let route = Route {
            port: 0,
            target,
            cards: vec!["http://127.0.0.1:7002".into()],
        };
        let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let at = l.local_addr().unwrap();
        tokio::spawn(serve(l, route));
        format!("http://{at}")
    }

    fn client() -> reqwest::Client {
        reqwest::Client::builder()
            .no_proxy()
            .redirect(reqwest::redirect::Policy::none())
            .build()
            .unwrap()
    }

    fn headers_of_the_page(h: &reqwest::header::HeaderMap) {
        let csp = h["content-security-policy"].to_str().unwrap();
        for d in [
            "default-src 'self'",
            "script-src 'self'",
            "style-src 'self'",
            "img-src 'self' data: blob:",
            "connect-src 'self'",
            "frame-src http://127.0.0.1:7002",
            "frame-ancestors 'none'",
            "base-uri 'none'",
            "form-action 'self'",
        ] {
            assert!(csp.split(';').any(|x| x.trim() == d), "{d} in {csp}");
        }
        assert_eq!(h["x-content-type-options"], "nosniff");
        assert_eq!(h["referrer-policy"], "no-referrer");
    }

    #[tokio::test]
    async fn the_page_and_its_files_are_served_with_their_headers() {
        let base = start("127.0.0.1:1".into()).await;
        let c = client();
        for (path, file, kind) in [
            ("/", "index.html", "text/html"),
            ("/first", "index.html", "text/html"),
            ("/js/main.js", "js/main.js", "text/javascript"),
            ("/style.css", "style.css", "text/css"),
            (
                "/manifest.webmanifest",
                "manifest.webmanifest",
                "application/manifest+json",
            ),
            ("/icons/sesh-192.png", "icons/sesh-192.png", "image/png"),
        ] {
            let r = c.get(format!("{base}{path}")).send().await.unwrap();
            assert_eq!(r.status(), 200, "{path}");
            headers_of_the_page(r.headers());
            assert!(
                r.headers()["content-type"]
                    .to_str()
                    .unwrap()
                    .starts_with(kind),
                "{path}"
            );
            assert_eq!(r.headers()["cache-control"], "no-cache");
            let etag = r.headers()["etag"].clone();
            let body = r.bytes().await.unwrap();
            let want = FILES.iter().find(|f| f.path == file).unwrap().bytes;
            assert_eq!(&body[..], want, "{path}");
            let again = c
                .get(format!("{base}{path}"))
                .header("if-none-match", etag)
                .send()
                .await
                .unwrap();
            assert_eq!(again.status(), 304, "{path}");
        }
        for path in [
            "/test/frames.test.js",
            "/nothing",
            "/js/",
            "/../Cargo.toml",
            "/js/../index.html.bak",
            "/%2e%2e/Cargo.toml",
        ] {
            let r = c.get(format!("{base}{path}")).send().await.unwrap();
            assert_eq!(r.status(), 404, "{path}");
            headers_of_the_page(r.headers());
        }
        let r = c.post(format!("{base}/js/main.js")).send().await.unwrap();
        assert!(r.status() == 405 || r.status() == 404, "{}", r.status());
    }

    #[tokio::test]
    async fn a_policy_the_gateway_set_on_an_answer_is_kept() {
        // T058 (review): a sent file comes back sandboxed by the
        // gateway; the page's policy doesn't replace it.
        let gw = axum::Router::new().fallback(any(|| async {
            (
                [(
                    header::CONTENT_SECURITY_POLICY,
                    "default-src 'none'; sandbox",
                )],
                "file",
            )
        }));
        let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let at = l.local_addr().unwrap();
        tokio::spawn(async move { axum::serve(l, gw).await.unwrap() });
        let base = start(at.to_string()).await;
        let r = client()
            .get(format!("{base}/api/files/x"))
            .send()
            .await
            .unwrap();
        let csp: Vec<&str> = r
            .headers()
            .get_all("content-security-policy")
            .iter()
            .map(|v| v.to_str().unwrap())
            .collect();
        assert_eq!(csp, vec!["default-src 'none'; sandbox"]);
        assert_eq!(r.headers()["x-content-type-options"], "nosniff");
    }

    #[tokio::test]
    async fn api_paths_go_to_the_gateway_with_the_peer_and_no_forged_client() {
        // A stand-in for the gateway's chat listener: says back what came.
        let gw = axum::Router::new().fallback(any(|req: axum::extract::Request| async move {
            let (parts, body) = req.into_parts();
            let body = axum::body::to_bytes(body, 1 << 20).await.unwrap();
            let clients: Vec<String> = parts
                .headers
                .get_all("x-sesh-client")
                .iter()
                .map(|v| v.to_str().unwrap().to_string())
                .collect();
            axum::Json(serde_json::json!({
                "method": parts.method.as_str(),
                "path": parts.uri.path_and_query().map(|p| p.as_str()).unwrap_or(""),
                "client": clients,
                "origin": parts.headers.get("origin").and_then(|v| v.to_str().ok()),
                "cookie": parts.headers.get("cookie").and_then(|v| v.to_str().ok()),
                "page": parts.headers.get("x-sesh-page").and_then(|v| v.to_str().ok()),
                "body": String::from_utf8_lossy(&body),
            }))
        }));
        let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let at = l.local_addr().unwrap();
        tokio::spawn(async move { axum::serve(l, gw).await.unwrap() });
        let base = start(at.to_string()).await;
        let r = client()
            .post(format!("{base}/api/x?q=1"))
            .header("x-sesh-client", "10.9.9.9")
            .header("origin", "http://127.0.0.1:31337")
            .header("cookie", "__Host-sesh=abc")
            .header("x-sesh-page", "1")
            .body("hello")
            .send()
            .await
            .unwrap();
        assert_eq!(r.status(), 200);
        headers_of_the_page(r.headers());
        let v: serde_json::Value = r.json().await.unwrap();
        assert_eq!(v["method"], "POST");
        assert_eq!(v["path"], "/api/x?q=1");
        assert_eq!(v["client"], serde_json::json!(["127.0.0.1"]));
        assert_eq!(v["origin"], "http://127.0.0.1:31337");
        assert_eq!(v["cookie"], "__Host-sesh=abc");
        assert_eq!(v["page"], "1");
        assert_eq!(v["body"], "hello");
        // The operator's stylesheet comes from the gateway too.
        let t: serde_json::Value = client()
            .get(format!("{base}/theme.css"))
            .send()
            .await
            .unwrap()
            .json()
            .await
            .unwrap();
        assert_eq!(t["path"], "/theme.css");
    }

    #[tokio::test]
    async fn a_gateway_that_is_down_is_a_bad_gateway() {
        let gone = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let at = gone.local_addr().unwrap();
        drop(gone);
        let base = start(at.to_string()).await;
        let r = client().get(format!("{base}/api/me")).send().await.unwrap();
        assert_eq!(r.status(), 502);
    }
}
