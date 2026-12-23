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
//!   can't be reused for another host; HTTPS uses `CONNECT`.
//! - A WebSocket comes as SOCKS5 on the same listener (the browser's
//!   proxy rules send `ws` and `wss` to their fallback, `socks=`; threat
//!   model F1). It is a send: the port asks the core's [`Gate`], which
//!   asks the session's feature, and holds the connection until it says
//!   (ADR 0070 d1). With no gate, a socket is refused. A socket let open
//!   closes when the window it opened under closes ([`Until`]; specs/079
//!   FR-004), not only when either end does.
//! - Only ports 80 and 443 are reached, but for a test stack's allowed
//!   hosts (threat model F25).
//! - Each refused host is noted for its agent, and handed to the feature
//!   that drives the session once (`cx.session().refused()`), so a call
//!   can say a page or a part of it was blocked; a refused port is noted
//!   as `host:port`. Each host reached is told to the gate, which keeps it
//!   for the run's audit row (threat model F2). Nothing else of a request
//!   is kept or logged.
//! - In a test stack only, `allow` names hosts whose own (private)
//!   addresses pass, on any port: the stub's fake sites
//!   (`TEST_RELAXATIONS`).
//!
//! - What runs in the container is untrusted, and the gateway is every
//!   owner's, so what one listener holds for it is bounded (#254): it
//!   relays [`MAX_CONNECTIONS`] connections at once and closes any more,
//!   and a tunnel that has carried nothing either way for [`IDLE`] is
//!   closed.
//!
//! It names no feature: what runs in the container is the feature's.

use super::outside::{Unpinned, pinned};
use futures_util::future::BoxFuture;
use std::collections::{BTreeSet, HashMap, VecDeque};
use std::net::{IpAddr, SocketAddr};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::{Semaphore, watch};

/// What a refused request is answered with: the container's browser
/// shows it, and the feature says it in its own words.
pub const REFUSED: &str = "that address is on the home network; it can't be opened";

/// What a refused port is answered with.
pub const NOT_A_WEB_PORT: &str = "only ports 80 and 443 can be reached";

/// The most hosts kept refused for one agent until they are taken.
const KEPT: usize = 50;

/// The most hosts kept reached for one agent until they are taken; more
/// are counted.
const REACHED_KEPT: usize = 500;

/// How long a socket waits for the session's feature to say.
const SOCKET_WAIT: Duration = Duration::from_secs(600);

/// How long a socket the gate let open stays open: until the session's
/// feature says the window it opened under has closed, or drops its end
/// (specs/079 FR-004).
pub struct Until(watch::Receiver<bool>);

impl Until {
    /// Open until `closed` says true, or its sender is gone.
    pub fn closed_by(closed: watch::Receiver<bool>) -> Until {
        Until(closed)
    }

    /// Whether the window has closed already.
    pub fn is_closed(&self) -> bool {
        *self.0.borrow() || self.0.has_changed().is_err()
    }

    /// Resolves once the window has closed.
    pub async fn closed(&mut self) {
        let _ = self.0.wait_for(|c| *c).await;
    }
}

/// What the egress port asks and tells the core.
pub trait Gate: Send + Sync {
    /// Whether `agent`'s socket to `host` may open (a WebSocket), and
    /// until when: the session's feature says, once it has decided.
    fn socket<'a>(&'a self, agent: &'a str, host: &'a str) -> BoxFuture<'a, Option<Until>>;
    /// The port connected `agent` to `host`.
    fn reached(&self, agent: &str, host: &str);
}

/// The hosts the egress port reached, by agent, until they are taken: by
/// name, or only counted (while the person drives).
#[derive(Default, Clone)]
pub struct Contacts(Arc<Mutex<HashMap<String, Reached>>>);

/// The hosts reached for one agent since they were last taken.
#[derive(Default, Clone, Debug, PartialEq)]
pub struct Reached {
    pub hosts: BTreeSet<String>,
    /// Connections not named: the person drove, or past the limit.
    pub unnamed: u64,
}

impl Reached {
    pub fn is_empty(&self) -> bool {
        self.hosts.is_empty() && self.unnamed == 0
    }
}

impl Contacts {
    /// `agent` reached `host`; `None`: counted, not named.
    pub fn note(&self, agent: &str, host: Option<&str>) {
        let mut m = self.0.lock().unwrap_or_else(|p| p.into_inner());
        let r = m.entry(agent.to_string()).or_default();
        match host.map(|h| h.trim_end_matches('.').to_ascii_lowercase()) {
            Some(h) if r.hosts.contains(&h) => {}
            Some(h) if r.hosts.len() < REACHED_KEPT => {
                r.hosts.insert(h);
            }
            _ => r.unnamed += 1,
        }
    }

    /// What `agent` reached since it was last taken.
    pub fn take(&self, agent: &str) -> Reached {
        self.0
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .remove(agent)
            .unwrap_or_default()
    }
}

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
    /// Test stacks only: hosts whose own addresses pass though private,
    /// on any port.
    pub allow: Vec<String>,
    pub refusals: Refusals,
    /// Asked for a socket, told each host reached: the kernel's. None:
    /// every socket is refused, and nothing is told.
    pub gate: Option<Arc<dyn Gate>>,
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
        self.serve_at_most(listener, MAX_CONNECTIONS).await
    }

    /// Serves `listener`, `most` connections at once: one more is closed
    /// as it comes, as the standalone proxy and forwarder close theirs.
    /// A failed accept (no descriptor left, say) waits a moment, so the
    /// loop never spins on it.
    async fn serve_at_most(self, listener: TcpListener, most: usize) {
        let slots = Arc::new(Semaphore::new(most));
        loop {
            let Ok((client, _)) = listener.accept().await else {
                tokio::time::sleep(ACCEPT_WAIT).await;
                continue;
            };
            let Ok(slot) = slots.clone().try_acquire_owned() else {
                drop(client);
                continue;
            };
            let p = self.clone();
            tokio::spawn(async move {
                let _slot = slot;
                let _ = p.handle(client).await;
            });
        }
    }

    /// Whether `port` may be reached on `host`: the web's own, or any on
    /// a test stack's allowed host.
    fn port_ok(&self, host: &str, port: u16) -> bool {
        matches!(port, 80 | 443) || self.allow.iter().any(|h| h.eq_ignore_ascii_case(host))
    }

    /// The addresses `host` may be reached at, under the port rule and
    /// the public-address rule; a refusal is noted.
    async fn reach(&self, host: &str, port: u16) -> Result<Vec<SocketAddr>, Refused> {
        if !self.port_ok(host, port) {
            self.refusals.note(&self.agent, &format!("{host}:{port}"));
            tracing::info!(agent = %self.agent, "egress refused: not a web port");
            return Err(Refused::Port);
        }
        let allow = self.allowed_ips().await;
        match pinned(host, port, &allow).await {
            Ok(a) => Ok(a),
            Err(Unpinned::NotPublic) => {
                self.refusals.note(&self.agent, host);
                tracing::info!(agent = %self.agent, "egress refused: home network");
                Err(Refused::Home)
            }
            Err(Unpinned::Unknown) => Err(Refused::Unknown),
        }
    }

    fn reached(&self, host: &str) {
        if let Some(g) = &self.gate {
            g.reached(&self.agent, host);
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
            // A WebSocket, as SOCKS5 (F1).
            if buf[0] == SOCKS5 {
                return self.socks(client, buf).await;
            }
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
        let addrs = match self.reach(&host, port).await {
            Ok(a) => a,
            Err(Refused::Port) => return reply(&mut client, 403, NOT_A_WEB_PORT).await,
            Err(Refused::Home) => return reply(&mut client, 403, REFUSED).await,
            Err(Refused::Unknown) => return reply(&mut client, 502, "no such host").await,
        };
        let Some(mut upstream) = connect_any(&addrs).await else {
            return reply(&mut client, 502, "can't connect").await;
        };
        self.reached(&host);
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
        tunnel(&mut client, &mut upstream, IDLE).await;
        Ok(())
    }

    /// A SOCKS5 connection: the browser's WebSocket (F1). No
    /// authentication, `CONNECT` only; the host and port pass the same
    /// rules as any request, and then the gate, which may hold it.
    async fn socks(&self, mut client: TcpStream, mut buf: Vec<u8>) -> std::io::Result<()> {
        // The greeting: version, the methods offered; "no authentication".
        fill(&mut client, &mut buf, 2).await?;
        let methods = usize::from(buf[1]);
        fill(&mut client, &mut buf, 2 + methods).await?;
        if !buf[2..2 + methods].contains(&0) {
            return client.write_all(&[SOCKS5, 0xff]).await;
        }
        client.write_all(&[SOCKS5, 0]).await?;
        buf.drain(..2 + methods);
        // The request: version, command, reserved, the address's type.
        fill(&mut client, &mut buf, 5).await?;
        if buf[0] != SOCKS5 || buf[1] != 1 {
            return socks_reply(&mut client, 7).await;
        }
        let (host, at) = match buf[3] {
            1 => {
                fill(&mut client, &mut buf, 10).await?;
                let ip = std::net::Ipv4Addr::new(buf[4], buf[5], buf[6], buf[7]);
                (ip.to_string(), 8)
            }
            3 => {
                let len = usize::from(buf[4]);
                fill(&mut client, &mut buf, 5 + len + 2).await?;
                let Ok(name) = std::str::from_utf8(&buf[5..5 + len]) else {
                    return socks_reply(&mut client, 8).await;
                };
                (name.to_string(), 5 + len)
            }
            4 => {
                fill(&mut client, &mut buf, 22).await?;
                let mut o = [0u8; 16];
                o.copy_from_slice(&buf[4..20]);
                (std::net::Ipv6Addr::from(o).to_string(), 20)
            }
            _ => return socks_reply(&mut client, 8).await,
        };
        if host.is_empty() {
            return socks_reply(&mut client, 8).await;
        }
        let port = u16::from_be_bytes([buf[at], buf[at + 1]]);
        let rest = buf.split_off(at + 2);
        let addrs = match self.reach(&host, port).await {
            Ok(a) => a,
            Err(Refused::Port | Refused::Home) => return socks_reply(&mut client, 2).await,
            Err(Refused::Unknown) => return socks_reply(&mut client, 4).await,
        };
        // A send: the session's feature says (and may hold it until the
        // person does), and says until when.
        let until = match &self.gate {
            Some(g) => tokio::time::timeout(SOCKET_WAIT, g.socket(&self.agent, &host))
                .await
                .ok()
                .flatten(),
            None => None,
        };
        let Some(mut until) = until else {
            return socks_reply(&mut client, 2).await;
        };
        let Some(mut upstream) = connect_any(&addrs).await else {
            return socks_reply(&mut client, 5).await;
        };
        if until.is_closed() {
            return socks_reply(&mut client, 2).await;
        }
        self.reached(&host);
        socks_reply(&mut client, 0).await?;
        if !rest.is_empty() {
            upstream.write_all(&rest).await?;
        }
        // Until either end closes, or the window it opened under does.
        tokio::select! {
            () = tunnel(&mut client, &mut upstream, IDLE) => {}
            _ = until.closed() => {}
        }
        Ok(())
    }
}

/// The most connections one agent's listener relays at once: what the
/// standalone proxy and forwarder cap theirs at.
pub const MAX_CONNECTIONS: usize = 256;

/// How long a tunnel may carry nothing either way before it is closed: a
/// page's quiet connection is opened again by the page; one held open to
/// keep its place is not kept.
pub const IDLE: Duration = Duration::from_secs(600);

/// How long the listener waits after an accept that failed.
const ACCEPT_WAIT: Duration = Duration::from_millis(100);

/// Relays bytes both ways between `a` and `b` until both have ended,
/// either fails, or nothing has passed either way for `idle`. When one
/// ends, the other is told and may go on sending until it ends too.
async fn tunnel(a: &mut TcpStream, b: &mut TcpStream, idle: Duration) {
    let (mut from_a, mut to_a) = a.split();
    let (mut from_b, mut to_b) = b.split();
    let (mut a_buf, mut b_buf) = (vec![0u8; 8192], vec![0u8; 8192]);
    let (mut a_open, mut b_open) = (true, true);
    while a_open || b_open {
        tokio::select! {
            n = from_a.read(&mut a_buf), if a_open => match n {
                Ok(0) => {
                    a_open = false;
                    let _ = to_b.shutdown().await;
                }
                Ok(n) => {
                    let sent = tokio::time::timeout(idle, to_b.write_all(&a_buf[..n])).await;
                    if !matches!(sent, Ok(Ok(()))) {
                        return;
                    }
                }
                Err(_) => return,
            },
            n = from_b.read(&mut b_buf), if b_open => match n {
                Ok(0) => {
                    b_open = false;
                    let _ = to_a.shutdown().await;
                }
                Ok(n) => {
                    let sent = tokio::time::timeout(idle, to_a.write_all(&b_buf[..n])).await;
                    if !matches!(sent, Ok(Ok(()))) {
                        return;
                    }
                }
                Err(_) => return,
            },
            () = tokio::time::sleep(idle) => return,
        }
    }
}

/// Why the port refused a host.
enum Refused {
    Port,
    Home,
    Unknown,
}

/// SOCKS's version byte.
const SOCKS5: u8 = 5;

/// Reads into `buf` until it holds `n` bytes.
async fn fill(client: &mut TcpStream, buf: &mut Vec<u8>, n: usize) -> std::io::Result<()> {
    let mut chunk = [0u8; 512];
    while buf.len() < n {
        let got = tokio::time::timeout(Duration::from_secs(30), client.read(&mut chunk))
            .await
            .map_err(|_| std::io::ErrorKind::TimedOut)??;
        if got == 0 {
            return Err(std::io::ErrorKind::UnexpectedEof.into());
        }
        buf.extend_from_slice(&chunk[..got]);
    }
    Ok(())
}

/// A SOCKS5 reply: `rep` 0 is success, 2 not allowed, 4 host unreachable,
/// 5 refused, 7 command not supported, 8 address type not supported.
async fn socks_reply(client: &mut TcpStream, rep: u8) -> std::io::Result<()> {
    client
        .write_all(&[SOCKS5, rep, 0, 1, 0, 0, 0, 0, 0, 0])
        .await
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
                gate: None,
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
                format!("GET http://{h}/ HTTP/1.1\r\nHost: {h}\r\n\r\n")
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
                gate: None,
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
                gate: None,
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

    /// A gate that lets sockets to one host open, and keeps what it was
    /// told, and the end that closes each socket it let open.
    #[derive(Default)]
    struct TestGate {
        open_to: String,
        asked: Mutex<Vec<String>>,
        contacts: Contacts,
        closers: Mutex<Vec<watch::Sender<bool>>>,
    }

    impl Gate for TestGate {
        fn socket<'a>(&'a self, agent: &'a str, host: &'a str) -> BoxFuture<'a, Option<Until>> {
            Box::pin(async move {
                self.asked.lock().unwrap().push(format!("{agent} {host}"));
                if host != self.open_to {
                    return None;
                }
                let (tx, rx) = watch::channel(false);
                self.closers.lock().unwrap().push(tx);
                Some(Until::closed_by(rx))
            })
        }
        fn reached(&self, agent: &str, host: &str) {
            self.contacts.note(agent, Some(host));
        }
    }

    /// A site on loopback that answers every connection with `hi`.
    async fn hello_site() -> u16 {
        let site = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = site.local_addr().unwrap().port();
        tokio::spawn(async move {
            loop {
                let Ok((mut s, _)) = site.accept().await else {
                    return;
                };
                tokio::spawn(async move {
                    let mut buf = vec![0u8; 512];
                    let _ = s.read(&mut buf).await;
                    let _ = s.write_all(b"hi").await;
                });
            }
        });
        port
    }

    async fn proxy(
        allow: Vec<String>,
        refusals: Refusals,
        gate: Option<Arc<dyn Gate>>,
    ) -> SocketAddr {
        let l = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = l.local_addr().unwrap();
        tokio::spawn(
            Proxy {
                agent: "a1".into(),
                allow,
                refusals,
                gate,
            }
            .serve(l),
        );
        addr
    }

    /// A SOCKS5 CONNECT to `host:port` by name; the reply's code, and what
    /// came back after `ping` was sent when it succeeded.
    async fn socks(addr: SocketAddr, host: &str, port: u16) -> (u8, String) {
        let mut s = TcpStream::connect(addr).await.unwrap();
        s.write_all(&[5, 1, 0]).await.unwrap();
        let mut two = [0u8; 2];
        s.read_exact(&mut two).await.unwrap();
        assert_eq!(two, [5, 0], "no authentication");
        let mut req = vec![5, 1, 0, 3, host.len() as u8];
        req.extend_from_slice(host.as_bytes());
        req.extend_from_slice(&port.to_be_bytes());
        s.write_all(&req).await.unwrap();
        let mut rep = [0u8; 10];
        s.read_exact(&mut rep).await.unwrap();
        if rep[1] != 0 {
            return (rep[1], String::new());
        }
        s.write_all(b"ping").await.unwrap();
        let mut out = String::new();
        s.read_to_string(&mut out).await.unwrap();
        (0, out)
    }

    #[tokio::test]
    async fn a_websocket_comes_as_socks_and_opens_only_where_the_gate_says() {
        // Threat model F1 (ADR 0070 d1): a socket is a send; the gate
        // (the session's feature) says; with no gate, none opens; the home
        // network is refused before anyone is asked.
        let port = hello_site().await;
        let gate = Arc::new(TestGate {
            open_to: "localhost".into(),
            ..TestGate::default()
        });
        let refusals = Refusals::default();
        let addr = proxy(
            vec!["localhost".into(), "127.0.0.1".into()],
            refusals.clone(),
            Some(gate.clone()),
        )
        .await;
        assert_eq!(socks(addr, "localhost", port).await, (0, "hi".into()));
        assert_eq!(socks(addr, "127.0.0.1", port).await.0, 2, "not open there");
        assert_eq!(
            *gate.asked.lock().unwrap(),
            vec!["a1 localhost".to_string(), "a1 127.0.0.1".to_string()]
        );
        assert_eq!(
            gate.contacts
                .take("a1")
                .hosts
                .into_iter()
                .collect::<Vec<_>>(),
            vec!["localhost".to_string()],
            "only what was reached is told"
        );
        // The home network: refused, noted, and the gate never asked.
        assert_eq!(socks(addr, "10.0.0.1", 443).await.0, 2);
        assert_eq!(refusals.take("a1"), vec!["10.0.0.1".to_string()]);
        assert_eq!(gate.asked.lock().unwrap().len(), 2);
        // No gate: no socket.
        let ungated = proxy(vec!["localhost".into()], Refusals::default(), None).await;
        assert_eq!(socks(ungated, "localhost", port).await.0, 2);
    }

    #[tokio::test]
    async fn a_listener_relays_so_many_connections_at_once_and_closes_any_more() {
        // #254 (CWE-770): what runs in an agent's container can't hold
        // connections until the gateway has no descriptor left for any
        // owner. A connection past the most is closed as it comes, and
        // one is taken again when a place is free.
        let l = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = l.local_addr().unwrap();
        let p = Proxy {
            agent: "a1".into(),
            allow: vec![],
            refusals: Refusals::default(),
            gate: None,
        };
        tokio::spawn(p.serve_at_most(l, 2));
        // Whether a connection is served: a request with no host is
        // answered; one past the most is closed with nothing said.
        async fn served(addr: SocketAddr) -> bool {
            let mut s = TcpStream::connect(addr).await.unwrap();
            let _ = s.write_all(b"GET / HTTP/1.1\r\n\r\n").await;
            let mut out = String::new();
            let _ = tokio::time::timeout(Duration::from_secs(5), s.read_to_string(&mut out))
                .await
                .expect("answered or closed");
            out.starts_with("HTTP/1.1 400")
        }
        assert!(served(addr).await, "a place is free");
        // Two held open, saying nothing.
        let first = TcpStream::connect(addr).await.unwrap();
        let _second = TcpStream::connect(addr).await.unwrap();
        tokio::time::sleep(Duration::from_millis(100)).await;
        for _ in 0..3 {
            assert!(!served(addr).await, "one more is closed");
        }
        drop(first);
        let mut free = false;
        for _ in 0..50 {
            free = served(addr).await;
            if free {
                break;
            }
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
        assert!(free, "a place freed is taken again");
    }

    #[tokio::test]
    async fn a_tunnel_that_carries_nothing_is_closed() {
        // #254: a tunnel stays open while bytes pass either way, tells one
        // end when the other is done, and is closed once nothing has
        // passed for the time it may be idle.
        async fn pair() -> (TcpStream, TcpStream) {
            let l = TcpListener::bind("127.0.0.1:0").await.unwrap();
            let far = TcpStream::connect(l.local_addr().unwrap()).await.unwrap();
            (l.accept().await.unwrap().0, far)
        }
        let idle = Duration::from_millis(400);
        let (mut a, mut client) = pair().await;
        let (mut b, mut site) = pair().await;
        let ended = tokio::spawn(async move {
            let began = tokio::time::Instant::now();
            tunnel(&mut a, &mut b, idle).await;
            began.elapsed()
        });
        // Bytes pass both ways for longer than it may be idle.
        let mut got = [0u8; 4];
        for _ in 0..6 {
            client.write_all(b"ping").await.unwrap();
            site.read_exact(&mut got).await.unwrap();
            assert_eq!(&got, b"ping");
            site.write_all(b"pong").await.unwrap();
            client.read_exact(&mut got).await.unwrap();
            assert_eq!(&got, b"pong");
            tokio::time::sleep(Duration::from_millis(150)).await;
        }
        assert!(!ended.is_finished(), "open while it carries something");
        // Then nothing: both ends are closed, though neither closed it.
        let took = tokio::time::timeout(Duration::from_secs(5), ended)
            .await
            .expect("closed once idle")
            .unwrap();
        assert!(took >= Duration::from_millis(900), "{took:?}");
        let mut end = [0u8; 1];
        assert_eq!(client.read(&mut end).await.unwrap_or(0), 0);
        assert_eq!(site.read(&mut end).await.unwrap_or(0), 0);

        // One end done sending: the other is told, and still answers.
        let (mut a, mut client) = pair().await;
        let (mut b, mut site) = pair().await;
        let ended = tokio::spawn(async move { tunnel(&mut a, &mut b, idle).await });
        client.write_all(b"ask").await.unwrap();
        client.shutdown().await.unwrap();
        let mut asked = String::new();
        site.read_to_string(&mut asked).await.unwrap();
        assert_eq!(asked, "ask");
        site.write_all(b"answer").await.unwrap();
        drop(site);
        let mut answer = String::new();
        client.read_to_string(&mut answer).await.unwrap();
        assert_eq!(answer, "answer");
        tokio::time::timeout(Duration::from_secs(5), ended)
            .await
            .expect("ended with both ends")
            .unwrap();
    }

    #[tokio::test]
    async fn a_socket_closes_when_the_window_it_opened_under_does() {
        // specs/079 FR-004 (threat model F1, #162): a socket the gate let
        // open stays open while the site does, and closes when the gate's
        // end says its window closed, though the site never closes it.
        let site = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = site.local_addr().unwrap().port();
        tokio::spawn(async move {
            let (mut s, _) = site.accept().await.unwrap();
            let _ = s.write_all(b"hi").await;
            // Held open: read until the other end goes.
            let mut buf = [0u8; 64];
            while s.read(&mut buf).await.is_ok_and(|n| n > 0) {}
        });
        let gate = Arc::new(TestGate {
            open_to: "localhost".into(),
            ..TestGate::default()
        });
        let addr = proxy(
            vec!["localhost".into()],
            Refusals::default(),
            Some(gate.clone()),
        )
        .await;
        let mut s = TcpStream::connect(addr).await.unwrap();
        s.write_all(&[5, 1, 0]).await.unwrap();
        let mut two = [0u8; 2];
        s.read_exact(&mut two).await.unwrap();
        let mut req = vec![5, 1, 0, 3, 9];
        req.extend_from_slice(b"localhost");
        req.extend_from_slice(&port.to_be_bytes());
        s.write_all(&req).await.unwrap();
        let mut rep = [0u8; 10];
        s.read_exact(&mut rep).await.unwrap();
        assert_eq!(rep[1], 0, "opened");
        let mut hi = [0u8; 2];
        s.read_exact(&mut hi).await.unwrap();
        assert_eq!(&hi, b"hi");
        let mut more = [0u8; 8];
        assert!(
            tokio::time::timeout(Duration::from_millis(200), s.read(&mut more))
                .await
                .is_err(),
            "still open while its window is"
        );
        let closer = gate.closers.lock().unwrap().pop().unwrap();
        closer.send(true).unwrap();
        let n = tokio::time::timeout(Duration::from_secs(2), s.read(&mut more))
            .await
            .expect("closed with its window")
            .unwrap_or(0);
        assert_eq!(n, 0, "closed, nothing more");
    }

    #[tokio::test]
    async fn only_the_webs_ports_are_reached_and_each_host_reached_is_told() {
        // Threat model F25 (ADR 0070 d4): ports 80 and 443 only, by
        // CONNECT, GET or SOCKS, but on a test stack's allowed host; a
        // refused port is noted as host:port. F2: each host reached is
        // told to the gate.
        let refusals = Refusals::default();
        let gate = Arc::new(TestGate::default());
        let addr = proxy(vec![], refusals.clone(), Some(gate.clone())).await;
        for req in [
            "CONNECT 93.184.216.34:22 HTTP/1.1\r\n\r\n",
            "CONNECT 93.184.216.34:8443 HTTP/1.1\r\n\r\n",
            "GET http://93.184.216.34:8080/ HTTP/1.1\r\nHost: x\r\n\r\n",
        ] {
            let out = ask(addr, req).await;
            assert!(out.starts_with("HTTP/1.1 403"), "{req}: {out}");
            assert!(out.contains("80 and 443"), "{out}");
        }
        assert_eq!(socks(addr, "93.184.216.34", 25).await.0, 2);
        assert_eq!(
            refusals.take("a1"),
            vec![
                "93.184.216.34:22".to_string(),
                "93.184.216.34:8443".into(),
                "93.184.216.34:8080".into(),
                "93.184.216.34:25".into()
            ]
        );
        assert!(gate.asked.lock().unwrap().is_empty(), "refused first");
        // A test stack's allowed host, on its own port: reached, and told.
        let port = hello_site().await;
        let allowed = proxy(
            vec!["127.0.0.1".into()],
            Refusals::default(),
            Some(gate.clone()),
        )
        .await;
        let out = ask(
            allowed,
            &format!("GET http://127.0.0.1:{port}/ HTTP/1.1\r\nHost: x\r\n\r\n"),
        )
        .await;
        assert!(out.ends_with("hi"), "{out}");
        assert_eq!(
            gate.contacts
                .take("a1")
                .hosts
                .into_iter()
                .collect::<Vec<_>>(),
            vec!["127.0.0.1".to_string()]
        );
    }

    #[test]
    fn hosts_reached_are_kept_by_agent_named_once_or_counted() {
        // F2: by agent, lowercase, each once; unnamed while the person
        // drives; handed out once.
        let c = Contacts::default();
        c.note("a1", Some("Example.org."));
        c.note("a1", Some("example.org"));
        c.note("a1", Some("cdn.example.net"));
        c.note("a1", None);
        c.note("b1", Some("other.example"));
        let r = c.take("a1");
        assert_eq!(
            r.hosts.iter().cloned().collect::<Vec<_>>(),
            vec!["cdn.example.net".to_string(), "example.org".into()]
        );
        assert_eq!(r.unnamed, 1);
        assert!(c.take("a1").is_empty(), "handed out once");
        assert_eq!(c.take("b1").hosts.len(), 1);
        for i in 0..(REACHED_KEPT + 3) {
            c.note("a1", Some(&format!("h{i}.example")));
        }
        let r = c.take("a1");
        assert_eq!((r.hosts.len(), r.unnamed), (REACHED_KEPT, 3));
    }
}
