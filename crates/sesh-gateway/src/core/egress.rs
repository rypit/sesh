//! The egress port (`:7004`; specs/010 research.md R4, ADR 0013, ADR 0043
//! d8): the one way out of a session's container. Each agent's container
//! reaches the gateway's address on its own network and nothing else
//! (`sesh_core::layout`); the gateway listens there, one listener an
//! agent, so every request it relays is known to be that agent's.
//!
//! - It is an HTTP proxy that resolves each host itself, under the core's
//!   one public-address rule (`outside::pinned`): a host any of whose
//!   addresses is on the home network (private, shared, loopback,
//!   link-local, unique-local, the metadata address, `localhost`) is
//!   refused with 403 and the words "home network", and the proxy connects
//!   only to the addresses it checked, so DNS rebinding can't move it.
//! - Plain HTTP is forwarded one request a connection (`Connection:
//!   close`), its request line in origin form, so a kept-alive connection
//!   can't be reused for another host; HTTPS and WebSockets use `CONNECT`.
//! - Each refused host is noted for its agent, and handed to the feature
//!   that drives the session once (`cx.session().refused()`), so a call
//!   can say a page or a part of it was blocked. Nothing else of a request
//!   is kept or logged.
//! - In a test stack only, `allow` names hosts whose own (private)
//!   addresses pass: the stub's fake sites (`TEST_RELAXATIONS`).
//!
//! It names no feature: what runs in the container is the feature's.

use super::outside::{Unpinned, pinned};
use std::collections::{HashMap, VecDeque};
use std::net::{IpAddr, SocketAddr};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};

/// What a refused request is answered with: the container's browser
/// shows it, and the feature says it in its own words.
pub const REFUSED: &str = "that address is on the home network; it can't be opened";

/// The most hosts kept refused for one agent until they are taken.
const KEPT: usize = 50;

/// Refusals the egress port made, by agent, until they are taken.
#[derive(Default, Clone)]
pub struct Refusals(Arc<Mutex<HashMap<String, VecDeque<String>>>>);

impl Refusals {
    pub fn note(&self, agent: &str, host: &str) {
        let mut m = self.0.lock().unwrap_or_else(|p| p.into_inner());
        let q = m.entry(agent.to_string()).or_default();
        q.push_back(host.to_string());
        while q.len() > KEPT {
            q.pop_front();
        }
    }

    /// The hosts refused for `agent` since they were last taken.
    pub fn take(&self, agent: &str) -> Vec<String> {
        self.0
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .remove(agent)
            .map(Vec::from)
            .unwrap_or_default()
    }
}

/// A request head as the proxy needs it.
#[derive(Debug, PartialEq)]
pub enum Head {
    /// `CONNECT host:port`.
    Connect { host: String, port: u16 },
    /// An absolute-form request, forwarded with its request line in origin
    /// form and `Connection: close`.
    Forward {
        host: String,
        port: u16,
        head: Vec<u8>,
    },
}

/// Parses a proxy request's head (everything up to the blank line).
pub fn parse_head(raw: &[u8]) -> Result<Head, &'static str> {
    let text = std::str::from_utf8(raw).map_err(|_| "bad request")?;
    let mut lines = text.split("\r\n");
    let first = lines.next().ok_or("bad request")?;
    let mut parts = first.split(' ');
    let (method, target, version) = (
        parts.next().ok_or("bad request")?,
        parts.next().ok_or("bad request")?,
        parts.next().ok_or("bad request")?,
    );
    if !version.starts_with("HTTP/1.") || parts.next().is_some() || method.is_empty() {
        return Err("bad request");
    }
    if method == "CONNECT" {
        let (host, port) = split_host_port(target, 443)?;
        if host.is_empty() {
            return Err("bad host");
        }
        return Ok(Head::Connect { host, port });
    }
    let url = url::Url::parse(target).map_err(|_| "only absolute http addresses")?;
    if url.scheme() != "http" {
        return Err("only http and https addresses can be opened");
    }
    let host = url
        .host_str()
        .ok_or("no host")?
        .trim_matches(['[', ']'])
        .to_string();
    let port = url.port_or_known_default().unwrap_or(80);
    let mut path = url.path().to_string();
    if let Some(q) = url.query() {
        path.push('?');
        path.push_str(q);
    }
    let mut out = format!("{method} {path} {version}\r\n");
    for l in lines.filter(|l| !l.is_empty()) {
        let name = l
            .split(':')
            .next()
            .unwrap_or("")
            .trim()
            .to_ascii_lowercase();
        if name == "connection" || name == "keep-alive" || name.starts_with("proxy-") {
            continue;
        }
        out.push_str(l);
        out.push_str("\r\n");
    }
    out.push_str("Connection: close\r\n\r\n");
    Ok(Head::Forward {
        host,
        port,
        head: out.into_bytes(),
    })
}

fn split_host_port(target: &str, default: u16) -> Result<(String, u16), &'static str> {
    if let Some(rest) = target.strip_prefix('[') {
        let (h, p) = rest.split_once(']').ok_or("bad host")?;
        let port = match p.strip_prefix(':') {
            Some(p) => p.parse().map_err(|_| "bad port")?,
            None => default,
        };
        return Ok((h.to_string(), port));
    }
    match target.rsplit_once(':') {
        Some((h, p)) => Ok((h.to_string(), p.parse().map_err(|_| "bad port")?)),
        None => Ok((target.to_string(), default)),
    }
}

/// Connects to the first of `addrs` that answers (a host on both families
/// may listen on one only).
async fn connect_any(addrs: &[SocketAddr]) -> Option<TcpStream> {
    for a in addrs {
        if let Ok(Ok(s)) =
            tokio::time::timeout(Duration::from_secs(10), TcpStream::connect(a)).await
        {
            return Some(s);
        }
    }
    None
}

/// One agent's way out: its listener's requests, relayed.
#[derive(Clone)]
pub struct Proxy {
    pub agent: String,
    /// Test stacks only: hosts whose own addresses pass though private.
    pub allow: Vec<String>,
    pub refusals: Refusals,
}

impl Proxy {
    async fn allowed_ips(&self) -> Vec<IpAddr> {
        let mut out = vec![];
        for h in &self.allow {
            if let Ok(a) = tokio::net::lookup_host((h.as_str(), 80)).await {
                out.extend(a.map(|a| a.ip()));
            }
        }
        out
    }

    /// Serves `listener` until the task is dropped.
    pub async fn serve(self, listener: TcpListener) {
        loop {
            let Ok((client, _)) = listener.accept().await else {
                continue;
            };
            let p = self.clone();
            tokio::spawn(async move {
                let _ = p.handle(client).await;
            });
        }
    }

    async fn handle(&self, mut client: TcpStream) -> std::io::Result<()> {
        let mut buf = Vec::with_capacity(4096);
        let mut chunk = [0u8; 4096];
        let head_end = loop {
            let n = tokio::time::timeout(Duration::from_secs(30), client.read(&mut chunk))
                .await
                .map_err(|_| std::io::ErrorKind::TimedOut)??;
            if n == 0 {
                return Ok(());
            }
            buf.extend_from_slice(&chunk[..n]);
            if let Some(i) = buf.windows(4).position(|w| w == b"\r\n\r\n") {
                break i + 4;
            }
            if buf.len() > 64 * 1024 {
                return reply(&mut client, 431, "request head too large").await;
            }
        };
        let head = match parse_head(&buf[..head_end]) {
            Ok(h) => h,
            Err(why) => return reply(&mut client, 400, why).await,
        };
        let (host, port) = match &head {
            Head::Connect { host, port } | Head::Forward { host, port, .. } => {
                (host.clone(), *port)
            }
        };
        let allow = self.allowed_ips().await;
        let addrs = match pinned(&host, port, &allow).await {
            Ok(a) => a,
            Err(Unpinned::NotPublic) => {
                self.refusals.note(&self.agent, &host);
                tracing::info!(agent = %self.agent, "egress refused: home network");
                return reply(&mut client, 403, REFUSED).await;
            }
            Err(Unpinned::Unknown) => return reply(&mut client, 502, "no such host").await,
        };
        let Some(mut upstream) = connect_any(&addrs).await else {
            return reply(&mut client, 502, "can't connect").await;
        };
        match head {
            Head::Connect { .. } => {
                client
                    .write_all(b"HTTP/1.1 200 Connection established\r\n\r\n")
                    .await?;
            }
            Head::Forward { head, .. } => upstream.write_all(&head).await?,
        }
        if buf.len() > head_end {
            upstream.write_all(&buf[head_end..]).await?;
        }
        let _ = tokio::io::copy_bidirectional(&mut client, &mut upstream).await;
        Ok(())
    }
}

async fn reply(client: &mut TcpStream, status: u16, why: &str) -> std::io::Result<()> {
    let reason = match status {
        400 => "Bad Request",
        403 => "Forbidden",
        431 => "Request Header Fields Too Large",
        _ => "Bad Gateway",
    };
    let body = format!("{why}\n");
    client
        .write_all(
            format!(
                "HTTP/1.1 {status} {reason}\r\nContent-Type: text/plain\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                body.len()
            )
            .as_bytes(),
        )
        .await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn heads_are_parsed_and_rewritten_for_one_request_per_connection() {
        // L-EGR-022
        assert_eq!(
            parse_head(b"CONNECT example.org:443 HTTP/1.1\r\nHost: example.org:443\r\n\r\n")
                .unwrap(),
            Head::Connect {
                host: "example.org".into(),
                port: 443
            }
        );
        assert_eq!(
            parse_head(b"CONNECT [2606:4700::1111]:443 HTTP/1.1\r\n\r\n").unwrap(),
            Head::Connect {
                host: "2606:4700::1111".into(),
                port: 443
            }
        );
        let Head::Forward { host, port, head } = parse_head(
            b"GET http://fake.test:8000/a?b=1 HTTP/1.1\r\nHost: fake.test:8000\r\nProxy-Connection: keep-alive\r\nConnection: keep-alive\r\nProxy-Authorization: x\r\nAccept: */*\r\n\r\n",
        )
        .unwrap() else {
            panic!()
        };
        assert_eq!((host.as_str(), port), ("fake.test", 8000));
        let h = String::from_utf8(head).unwrap();
        assert!(h.starts_with("GET /a?b=1 HTTP/1.1\r\n"), "{h}");
        assert!(h.contains("Host: fake.test:8000\r\n") && h.contains("Accept: */*\r\n"));
        assert!(!h.to_lowercase().contains("keep-alive") && !h.contains("Proxy-"));
        assert!(h.ends_with("Connection: close\r\n\r\n"));
        for junk in [
            &b"GET ftp://x/ HTTP/1.1\r\n\r\n"[..],
            b"GET https://x/ HTTP/1.1\r\n\r\n",
            b"GET /relative HTTP/1.1\r\n\r\n",
            b"nonsense\r\n\r\n",
            b"GET http://x/ HTTP/2\r\n\r\n",
            b"CONNECT :443 HTTP/1.1\r\n\r\n",
            b"CONNECT x:port HTTP/1.1\r\n\r\n",
        ] {
            assert!(
                parse_head(junk).is_err(),
                "{}",
                String::from_utf8_lossy(junk)
            );
        }
    }

    async fn ask(addr: SocketAddr, req: &str) -> String {
        let mut s = TcpStream::connect(addr).await.unwrap();
        s.write_all(req.as_bytes()).await.unwrap();
        let mut out = String::new();
        s.read_to_string(&mut out).await.unwrap();
        out
    }

    #[tokio::test]
    async fn the_home_network_is_refused_and_each_refusal_is_noted_once() {
        // L-EGR-019: private, CGNAT and Tailscale, loopback, link-local
        // and the metadata address, unique-local and `localhost`, by
        // CONNECT or GET; each refused host is handed out once, by agent.
        let l = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = l.local_addr().unwrap();
        let refusals = Refusals::default();
        tokio::spawn(
            Proxy {
                agent: "a1".into(),
                allow: vec![],
                refusals: refusals.clone(),
            }
            .serve(l),
        );
        let hosts = [
            "10.0.0.1",
            "192.168.1.1",
            "100.100.100.100",
            "127.0.0.1",
            "169.254.169.254",
            "[fd7a:115c:a1e0::1]",
            "[::1]",
            "localhost",
        ];
        for (i, h) in hosts.iter().enumerate() {
            let req = if i % 2 == 0 {
                format!("CONNECT {h}:443 HTTP/1.1\r\n\r\n")
            } else {
                format!("GET http://{h}:9/ HTTP/1.1\r\nHost: {h}\r\n\r\n")
            };
            let out = ask(addr, &req).await;
            assert!(out.starts_with("HTTP/1.1 403"), "{req}: {out}");
            assert!(out.contains("home network"), "{out}");
        }
        let got = refusals.take("a1");
        assert_eq!(got.len(), hosts.len(), "{got:?}");
        assert_eq!(got[0], "10.0.0.1");
        assert!(refusals.take("a1").is_empty(), "handed out once");
        assert!(
            refusals.take("b1").is_empty(),
            "another agent's are its own"
        );
    }

    #[tokio::test]
    async fn an_allowed_address_is_reached_and_its_reply_relayed() {
        // L-EGR-022: forwarded in origin form with `Connection: close`;
        // a test stack's allowed host passes though private.
        let site = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let site_port = site.local_addr().unwrap().port();
        tokio::spawn(async move {
            let (mut s, _) = site.accept().await.unwrap();
            let mut buf = vec![0u8; 2048];
            let n = s.read(&mut buf).await.unwrap();
            let req = String::from_utf8_lossy(&buf[..n]).to_string();
            let body =
                if req.starts_with("GET /hello HTTP/1.1") && req.contains("Connection: close") {
                    "hi"
                } else {
                    "bad"
                };
            s.write_all(
                format!(
                    "HTTP/1.1 200 OK\r\nContent-Length: {}\r\n\r\n{body}",
                    body.len()
                )
                .as_bytes(),
            )
            .await
            .unwrap();
        });
        let l = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = l.local_addr().unwrap();
        tokio::spawn(
            Proxy {
                agent: "a1".into(),
                allow: vec!["127.0.0.1".into()],
                refusals: Refusals::default(),
            }
            .serve(l),
        );
        let out = ask(
            addr,
            &format!(
                "GET http://127.0.0.1:{site_port}/hello HTTP/1.1\r\nHost: 127.0.0.1\r\nProxy-Connection: keep-alive\r\n\r\n"
            ),
        )
        .await;
        assert!(out.ends_with("hi"), "{out}");
        // Without the test stack's allowance the same host is refused.
        let l = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let strict = l.local_addr().unwrap();
        tokio::spawn(
            Proxy {
                agent: "a1".into(),
                allow: vec![],
                refusals: Refusals::default(),
            }
            .serve(l),
        );
        let out = ask(
            strict,
            &format!("GET http://127.0.0.1:{site_port}/hello HTTP/1.1\r\nHost: x\r\n\r\n"),
        )
        .await;
        assert!(out.starts_with("HTTP/1.1 403"), "{out}");
    }

    #[tokio::test]
    async fn a_name_is_resolved_once_and_every_address_must_pass() {
        // L-EGR-019 (DNS rebinding): what is connected to is exactly what
        // was checked; a name with any home address is refused whole.
        let a = pinned("localhost", 80, &[]).await;
        assert_eq!(a, Err(Unpinned::NotPublic));
        let ok = pinned("93.184.216.34", 443, &[]).await.unwrap();
        assert_eq!(ok, vec!["93.184.216.34:443".parse().unwrap()]);
        let v6 = pinned("[2606:4700::1111]", 443, &[]).await.unwrap();
        assert_eq!(v6.len(), 1);
        let lo: IpAddr = "127.0.0.1".parse().unwrap();
        assert!(pinned("127.0.0.1", 80, &[lo]).await.is_ok(), "test stacks");
        assert_eq!(
            pinned("no-such-host.invalid", 80, &[]).await,
            Err(Unpinned::Unknown)
        );
    }
}
