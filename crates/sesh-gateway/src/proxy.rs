//! `sesh-gateway proxy <port> <allow>...` (specs/073, ADR 0071): the one
//! way out of a service that fetches from the internet (ntfy's upstream,
//! SearXNG's engines, Miniflux's feeds).
//!
//! Such a service sits on internal networks only, so it reaches nothing
//! by itself, and is told to go out through this HTTP proxy (`CONNECT`
//! for https, an absolute-form request for plain http). The proxy holds
//! the one non-internal network and opens only what it was started with:
//!
//! - `public`: any host whose every address is public (the gateway's own
//!   rule, `core::outside::pinned`: resolved once and connected to as
//!   checked, so the home network, the host and the tailnet are refused),
//!   on ports 80 and 443 only;
//! - `public:<domain>`: the same, but only that domain and its subdomains
//!   (specs/083: SearXNG's engines, #198);
//! - `host:port`: that host on that port, whatever its address (the
//!   operator named it, as ntfy's upstream);
//! - `none`: nothing.
//!
//! `--own <address>`, once for each of `[gateway] own_addresses` (specs/081
//! FR-002), names the home's own addresses on the internet, which
//! `public` refuses as the gateway does.
//!
//! It reads no setting, holds no secret and keeps no log of what passes;
//! it is the gateway's binary only so that it is one more image to build
//! and pin.

use std::net::{IpAddr, SocketAddr};
use std::time::Duration;

use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::Semaphore;

use sesh_gateway_core::egress::{Head, parse_head};
use sesh_gateway_core::outside::{Unpinned, pinned};

/// At most this many connections at once; one more is closed at once.
pub const MAX_CONNECTIONS: usize = 256;
/// The ports `public` opens.
pub const PUBLIC_PORTS: [u16; 2] = [80, 443];
/// How long a request head may take, and how large it may be.
const HEAD_TIME: Duration = Duration::from_secs(30);
const HEAD_MAX: usize = 64 * 1024;

/// What a proxy opens.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Allow {
    /// Any public host on [`PUBLIC_PORTS`].
    pub public: bool,
    /// These hosts (lower case) on these ports.
    pub exact: Vec<(String, u16)>,
    /// These domains (lower case) and their subdomains, public, on
    /// [`PUBLIC_PORTS`].
    pub domains: Vec<String>,
}

impl Allow {
    /// Whether `host:port` may be opened, and if so under which rule:
    /// `Some(true)` for a public rule, `Some(false)` for a named one.
    fn rule(&self, host: &str, port: u16) -> Option<bool> {
        let host = host.trim_matches(['[', ']']).to_ascii_lowercase();
        if self.exact.iter().any(|(h, p)| *h == host && *p == port) {
            return Some(false);
        }
        if !PUBLIC_PORTS.contains(&port) {
            return None;
        }
        let name = host.trim_end_matches('.');
        let listed = self.domains.iter().any(|d| {
            name == d
                || name
                    .strip_suffix(d.as_str())
                    .is_some_and(|rest| rest.ends_with('.'))
        });
        (self.public || listed).then_some(true)
    }
}

/// A domain `public:` may name: two or more dot-separated labels of
/// letters, digits and hyphens, the last not all digits (no address).
fn domain(d: &str) -> Option<String> {
    let d = d.to_ascii_lowercase();
    let labels: Vec<&str> = d.split('.').collect();
    let ok = labels.len() >= 2
        && labels.iter().all(|l| {
            !l.is_empty()
                && l.len() <= 63
                && !l.starts_with('-')
                && !l.ends_with('-')
                && l.chars().all(|c| c.is_ascii_alphanumeric() || c == '-')
        })
        && !labels[labels.len() - 1].chars().all(|c| c.is_ascii_digit());
    ok.then_some(d)
}

/// What a proxy was started with.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Route {
    pub port: u16,
    pub allow: Allow,
    /// The home's own addresses on the internet: not public here.
    pub own: Vec<IpAddr>,
}

/// The arguments after `proxy`: a port, then `none`, or `public` and/or
/// `host:port` entries, with any number of `--own <address>`.
pub fn parse(args: &[String]) -> Result<Route, String> {
    const USAGE: &str = "usage: sesh-gateway proxy <port> [--own <address>]... none | public | public:<domain> | <host:port>...";
    let (port, all) = args.split_first().ok_or(USAGE)?;
    let port = port
        .parse::<u16>()
        .ok()
        .filter(|p| *p != 0)
        .ok_or_else(|| format!("{port:?} isn't a port"))?;
    let mut own = vec![];
    let mut rest = vec![];
    let mut it = all.iter();
    while let Some(a) = it.next() {
        if a == "--own" {
            let ip = it.next().ok_or(USAGE)?;
            own.push(
                ip.parse::<IpAddr>()
                    .map_err(|_| format!("--own {ip:?} isn't an address"))?,
            );
        } else {
            rest.push(a.as_str());
        }
    }
    if rest.is_empty() {
        return Err(USAGE.into());
    }
    let mut allow = Allow::default();
    if rest == ["none"] {
        return Ok(Route { port, allow, own });
    }
    for a in rest {
        if a == "public" {
            allow.public = true;
            continue;
        }
        if let Some(d) = a.strip_prefix("public:") {
            let d = domain(d).ok_or_else(|| format!("{a:?} doesn't name a domain"))?;
            allow.domains.push(d);
            continue;
        }
        let (host, p) = a
            .rsplit_once(':')
            .ok_or_else(|| format!("{a:?} isn't public or host:port"))?;
        let host_ok = !host.is_empty()
            && host
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '.');
        let p = p.parse::<u16>().ok().filter(|p| *p != 0);
        match (host_ok, p) {
            (true, Some(p)) => allow.exact.push((host.to_ascii_lowercase(), p)),
            _ => return Err(format!("{a:?} isn't public or host:port")),
        }
    }
    Ok(Route { port, allow, own })
}

/// Listens on `route.port` and relays until the process ends, the
/// home's own addresses set first.
pub async fn run(route: Route) -> std::io::Result<()> {
    sesh_gateway_core::outside::set_own_addresses(&route.own);
    let listener = TcpListener::bind(("0.0.0.0", route.port)).await?;
    eprintln!("sesh-gateway proxy: :{} for {:?}", route.port, route.allow);
    serve(listener, route.allow).await
}

/// Relays each connection `listener` accepts, as `allow` lets it.
pub async fn serve(listener: TcpListener, allow: Allow) -> std::io::Result<()> {
    let slots = std::sync::Arc::new(Semaphore::new(MAX_CONNECTIONS));
    let allow = std::sync::Arc::new(allow);
    loop {
        let (client, _) = listener.accept().await?;
        let Ok(slot) = slots.clone().try_acquire_owned() else {
            drop(client);
            continue;
        };
        let allow = allow.clone();
        tokio::spawn(async move {
            let _slot = slot;
            let _ = handle(client, &allow).await;
        });
    }
}

async fn handle(mut client: TcpStream, allow: &Allow) -> std::io::Result<()> {
    let mut buf = Vec::with_capacity(4096);
    let mut chunk = [0u8; 4096];
    let head_end = loop {
        let n = tokio::time::timeout(HEAD_TIME, client.read(&mut chunk))
            .await
            .map_err(|_| std::io::ErrorKind::TimedOut)??;
        if n == 0 {
            return Ok(());
        }
        buf.extend_from_slice(&chunk[..n]);
        if let Some(i) = buf.windows(4).position(|w| w == b"\r\n\r\n") {
            break i + 4;
        }
        if buf.len() > HEAD_MAX {
            return reply(&mut client, 431, "request head too large").await;
        }
    };
    let head = match parse_head(&buf[..head_end]) {
        Ok(h) => h,
        Err(why) => return reply(&mut client, 400, why).await,
    };
    let (host, port) = match &head {
        Head::Connect { host, port } | Head::Forward { host, port, .. } => (host.clone(), *port),
    };
    let addrs = match allow.rule(&host, port) {
        None => return reply(&mut client, 403, "not a place this service goes").await,
        Some(true) => match pinned(&host, port, &[]).await {
            Ok(a) => a,
            Err(Unpinned::NotPublic) => {
                return reply(&mut client, 403, "that address isn't public").await;
            }
            Err(Unpinned::Unknown) => return reply(&mut client, 502, "no such host").await,
        },
        Some(false) => match tokio::net::lookup_host((host.as_str(), port)).await {
            Ok(a) => a.collect(),
            Err(_) => return reply(&mut client, 502, "no such host").await,
        },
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

/// Connects to the first of `addrs` that answers.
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

    fn args(a: &[&str]) -> Vec<String> {
        a.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn it_takes_a_port_and_what_it_opens() {
        assert_eq!(
            parse(&args(&["3128", "none"])),
            Ok(Route {
                port: 3128,
                allow: Allow::default(),
                own: vec![],
            })
        );
        assert_eq!(
            parse(&args(&["3128", "public", "Stub-LLM:8000"])),
            Ok(Route {
                port: 3128,
                allow: Allow {
                    public: true,
                    exact: vec![("stub-llm".into(), 8000)],
                    domains: vec![],
                },
                own: vec![],
            })
        );
        // The home's own addresses (specs/081 FR-002), before or after.
        let own: Vec<std::net::IpAddr> =
            vec!["192.0.3.7".parse().unwrap(), "2001:db8::7".parse().unwrap()];
        assert_eq!(
            parse(&args(&[
                "3128",
                "--own",
                "192.0.3.7",
                "public",
                "--own",
                "2001:db8::7"
            ])),
            Ok(Route {
                port: 3128,
                allow: Allow {
                    public: true,
                    exact: vec![],
                    domains: vec![],
                },
                own: own.clone(),
            })
        );
        assert_eq!(
            parse(&args(&["3128", "none", "--own", "192.0.3.7"])).map(|r| r.own),
            Ok(own[..1].to_vec())
        );
        for bad in [
            &[][..],
            &["3128"][..],
            &["0", "public"][..],
            &["3128", "everything"][..],
            &["3128", "ntfy.sh"][..],
            &["3128", "ntfy.sh:0"][..],
            &["3128", "http://ntfy.sh:443"][..],
            &["3128", "none", "public"][..],
            &["3128", "--own", "192.0.3.7"][..],
            &["3128", "public", "--own"][..],
            &["3128", "public", "--own", "home.example"][..],
            &["3128", "public", "--own", "192.0.3.7:80"][..],
        ] {
            assert!(parse(&args(bad)).is_err(), "{bad:?}");
        }
    }

    #[test]
    fn public_opens_only_the_web_ports_and_a_name_only_its_own() {
        let a = Allow {
            public: true,
            exact: vec![("ntfy.sh".into(), 443)],
            domains: vec![],
        };
        assert_eq!(a.rule("example.com", 443), Some(true));
        assert_eq!(a.rule("example.com", 80), Some(true));
        assert_eq!(a.rule("example.com", 22), None, "F25: no other port");
        assert_eq!(a.rule("NTFY.sh", 443), Some(false));
        let n = Allow {
            public: false,
            exact: vec![("ntfy.sh".into(), 443)],
            domains: vec![],
        };
        assert_eq!(n.rule("ntfy.sh", 443), Some(false));
        assert_eq!(n.rule("ntfy.sh", 80), None);
        assert_eq!(n.rule("example.com", 443), None);
        assert_eq!(Allow::default().rule("ntfy.sh", 443), None);
    }

    #[test]
    fn a_public_domain_opens_only_that_domain_and_its_subdomains() {
        // specs/083 (#198): SearXNG's way out opens only its engines'
        // domains, each still checked as public when it connects.
        let r = parse(&args(&[
            "3128",
            "public:DuckDuckGo.com",
            "public:wikipedia.org",
        ]))
        .unwrap();
        assert_eq!(
            r.allow,
            Allow {
                public: false,
                exact: vec![],
                domains: vec!["duckduckgo.com".into(), "wikipedia.org".into()],
            }
        );
        let a = r.allow;
        assert_eq!(a.rule("duckduckgo.com", 443), Some(true));
        assert_eq!(a.rule("html.DuckDuckGo.com", 443), Some(true));
        assert_eq!(a.rule("en.wikipedia.org.", 80), Some(true));
        assert_eq!(a.rule("en.wikipedia.org", 22), None, "web ports only");
        for other in [
            "example.com",
            "evilduckduckgo.com",
            "duckduckgo.com.example.com",
            "wikipedia.org.evil",
            "org",
            "93.184.216.34",
            "[2606:2800:220:1::]",
        ] {
            assert_eq!(a.rule(other, 443), None, "{other}");
        }
        for bad in [
            &["3128", "public:"][..],
            &["3128", "public:com"][..],
            &["3128", "public:.com"][..],
            &["3128", "public:a..com"][..],
            &["3128", "public:*.duckduckgo.com"][..],
            &["3128", "public:duckduckgo.com:443"][..],
            &["3128", "public:93.184.216.34"][..],
            &["3128", "none", "public:duckduckgo.com"][..],
        ] {
            assert!(parse(&args(bad)).is_err(), "{bad:?}");
        }
    }

    #[tokio::test]
    async fn a_domain_outside_the_list_is_refused_before_any_lookup() {
        let front = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let door = front.local_addr().unwrap();
        tokio::spawn(serve(
            front,
            Allow {
                domains: vec!["duckduckgo.com".into()],
                ..Allow::default()
            },
        ));
        let r = ask(door, "CONNECT example.com:443 HTTP/1.1\r\n\r\n").await;
        assert!(r.starts_with("HTTP/1.1 403"), "{r}");
        assert!(r.ends_with("not a place this service goes\n"), "{r}");
    }

    async fn ask(door: SocketAddr, head: &str) -> String {
        let mut c = TcpStream::connect(door).await.unwrap();
        c.write_all(head.as_bytes()).await.unwrap();
        let mut back = vec![];
        let _ = tokio::time::timeout(Duration::from_secs(5), c.read_to_end(&mut back)).await;
        String::from_utf8_lossy(&back).into_owned()
    }

    #[tokio::test]
    async fn the_home_network_and_unnamed_places_are_refused() {
        // A service on loopback: private, so `public` doesn't open it.
        let service = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let at = service.local_addr().unwrap();
        tokio::spawn(async move {
            while let Ok((mut s, _)) = service.accept().await {
                tokio::spawn(async move {
                    let mut buf = [0u8; 256];
                    let n = s.read(&mut buf).await.unwrap_or(0);
                    let got = String::from_utf8_lossy(&buf[..n]).into_owned();
                    let body = got.lines().next().unwrap_or("").to_string();
                    let _ = s
                        .write_all(
                            format!(
                                "HTTP/1.1 200 OK\r\nContent-Length: {}\r\n\r\n{body}",
                                body.len()
                            )
                            .as_bytes(),
                        )
                        .await;
                });
            }
        });
        let front = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let door = front.local_addr().unwrap();
        tokio::spawn(serve(
            front,
            Allow {
                public: true,
                exact: vec![("localhost".into(), at.port())],
                domains: vec![],
            },
        ));
        // Public, but a private address: refused (F25's rule).
        let r = ask(door, "CONNECT 127.0.0.1:443 HTTP/1.1\r\nHost: x\r\n\r\n").await;
        assert!(r.starts_with("HTTP/1.1 403"), "{r}");
        let r = ask(door, "GET http://10.0.0.1/ HTTP/1.1\r\nHost: x\r\n\r\n").await;
        assert!(r.starts_with("HTTP/1.1 403"), "{r}");
        // Another port: refused before any lookup.
        let r = ask(door, "CONNECT example.com:22 HTTP/1.1\r\n\r\n").await;
        assert!(r.starts_with("HTTP/1.1 403"), "{r}");
        // Not a proxy request.
        let r = ask(door, "GET / HTTP/1.1\r\nHost: x\r\n\r\n").await;
        assert!(r.starts_with("HTTP/1.1 400"), "{r}");
        // The named place, private or not, plain http, in origin form.
        let r = ask(
            door,
            &format!(
                "GET http://localhost:{}/feed?x=1 HTTP/1.1\r\nHost: localhost\r\nProxy-Connection: keep-alive\r\n\r\n",
                at.port()
            ),
        )
        .await;
        assert!(r.starts_with("HTTP/1.1 200"), "{r}");
        assert!(r.ends_with("GET /feed?x=1 HTTP/1.1"), "{r}");
        // And by CONNECT.
        let mut c = TcpStream::connect(door).await.unwrap();
        c.write_all(format!("CONNECT localhost:{} HTTP/1.1\r\n\r\n", at.port()).as_bytes())
            .await
            .unwrap();
        let mut first = [0u8; 39];
        c.read_exact(&mut first).await.unwrap();
        assert_eq!(&first, b"HTTP/1.1 200 Connection established\r\n\r\n");
        // Nothing allowed at all.
        let none = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let shut = none.local_addr().unwrap();
        tokio::spawn(serve(none, Allow::default()));
        let r = ask(
            shut,
            &format!("CONNECT localhost:{} HTTP/1.1\r\n\r\n", at.port()),
        )
        .await;
        assert!(r.starts_with("HTTP/1.1 403"), "{r}");
    }
}
