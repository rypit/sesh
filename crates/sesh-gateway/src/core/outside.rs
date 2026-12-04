//! A feature's way out (specs/037 contract §4 `outside`; ADR 0043 d5;
//! constitution II): an HTTP client that reaches only the hosts the
//! feature declared, reads every reply under the declared limit, and
//! refuses home-network addresses where the declaration says the public
//! internet.
//!
//! - [`read`] is the core's one reader of an outside reply's body
//!   (specs/020 R1): a reply announcing more than its limit is refused
//!   unread, and one that passes the limit while being read is refused
//!   there. Nothing is cut, so a partial reply is never parsed.
//! - [`public`] is the one rule for what is on the public internet
//!   (specs/010 R4, specs/020 R2): never a private, shared (CGNAT and
//!   Tailscale), loopback, link-local, unique-local, multicast,
//!   unspecified, documentation or reserved address.
//! - A failure says how it failed, in the core's words, never the
//!   service's address, a key or content (L-CNT-036).

use super::cx::Refusal;
use super::declare::{Feature, Hosts, Outside as Declared, Words};
use super::seams::secrets::SecretValue;
use crate::core::cards::model::words::Slot;
use serde_json::Value;
use std::net::{IpAddr, Ipv4Addr, SocketAddr};
use std::time::Duration;

// ---------------------------------------------------------------------------
// Reading a reply

/// Why a reply couldn't be read.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ReadFailed {
    /// Larger than the limit: refused, never cut.
    TooLarge,
    /// The connection failed while reading.
    Broken,
}

/// The whole body of `resp`, if it is at most `limit` bytes.
pub async fn read(mut resp: reqwest::Response, limit: usize) -> Result<Vec<u8>, ReadFailed> {
    if resp.content_length().is_some_and(|n| n > limit as u64) {
        return Err(ReadFailed::TooLarge);
    }
    let mut body = Vec::new();
    loop {
        match resp.chunk().await {
            Ok(Some(c)) => {
                if body.len() + c.len() > limit {
                    return Err(ReadFailed::TooLarge);
                }
                body.extend_from_slice(&c);
            }
            Ok(None) => return Ok(body),
            Err(_) => return Err(ReadFailed::Broken),
        }
    }
}

/// The body parsed as JSON, under `limit`.
pub async fn read_json(resp: reqwest::Response, limit: usize) -> Result<Value, ReadFailed> {
    let b = read(resp, limit).await?;
    serde_json::from_slice(&b).map_err(|_| ReadFailed::Broken)
}

// ---------------------------------------------------------------------------
// The public internet

/// Whether `ip` is on the public internet.
pub fn public(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(v4) => public_v4(v4),
        IpAddr::V6(v6) => {
            if let Some(v4) = v6.to_ipv4_mapped() {
                return public_v4(v4);
            }
            // IPv4-compatible (::a.b.c.d, deprecated): judged as IPv4.
            if v6.segments()[..6].iter().all(|x| *x == 0) && !v6.is_loopback() {
                return !v6.is_unspecified() && public_v4(v6.to_ipv4().expect("compatible"));
            }
            let s = v6.segments();
            !(v6.is_loopback()
                || v6.is_unspecified()
                || v6.is_multicast()
                || (s[0] & 0xfe00) == 0xfc00 // unique local fc00::/7
                || (s[0] & 0xffc0) == 0xfe80 // link-local fe80::/10
                || (s[0] & 0xffc0) == 0xfec0 // site-local (deprecated)
                || (s[0] == 0x2001 && s[1] == 0x0db8) // documentation
                || (s[0] == 0x0064 && s[1] == 0xff9b) // NAT64
                || s[0] == 0x2002) // 6to4
        }
    }
}

fn public_v4(ip: Ipv4Addr) -> bool {
    let o = ip.octets();
    !(ip.is_private()
        || ip.is_loopback()
        || ip.is_link_local()
        || ip.is_unspecified()
        || ip.is_broadcast()
        || ip.is_multicast()
        || ip.is_documentation()
        || o[0] == 0
        || (o[0] == 100 && (o[1] & 0xc0) == 64)
        || (o[0] == 192 && o[1] == 0 && o[2] == 0)
        || (o[0] == 198 && (o[1] & 0xfe) == 18)
        || o[0] >= 240)
}

// ---------------------------------------------------------------------------
// The handle

/// A reply from an outside service, read whole under the limit.
#[derive(Debug, Clone)]
pub struct Reply {
    pub status: u16,
    pub body: Vec<u8>,
}

impl Reply {
    /// The body as JSON; `None` if it isn't.
    pub fn json(&self) -> Option<Value> {
        serde_json::from_slice(&self.body).ok()
    }
}

/// What a request carries besides its address.
#[derive(Default)]
pub struct Req<'b> {
    /// A JSON body (then the request is a POST).
    pub json: Option<&'b Value>,
    /// The feature's own credential, as a bearer token.
    pub bearer: Option<&'b SecretValue>,
    /// A credential in a header the service names.
    pub key_header: Option<(&'static str, &'b SecretValue)>,
}

/// A feature's HTTP client: only its declared hosts.
pub struct Http<'a> {
    feature: &'static Feature,
    rows: super::data::Rows<'a>,
}

const REFUSED_HOST: Words =
    Words::new("That address is not one this feature may reach; nothing was sent.");
const NOT_PUBLIC: Words =
    Words::new("That address is on a home or private network; nothing was sent.");
const TOO_LARGE: &str = "The reply from {} was larger than {} bytes; none of it was used.";
const UNREACHABLE: &str = "{} could not be reached.";
const BROKEN: &str = "{} sent a reply that could not be read.";

impl<'a> Http<'a> {
    pub(in crate::core) fn new(feature: &'static Feature, rows: super::data::Rows<'a>) -> Http<'a> {
        Http { feature, rows }
    }

    /// The declared service whose hosts admit `url`'s host.
    fn service(&self, url: &url::Url) -> Option<&'static Declared> {
        let host = url.host_str()?.trim_end_matches('.').to_ascii_lowercase();
        self.feature.outside.iter().find(|o| match o.hosts {
            Hosts::Named(names) => names.iter().any(|n| *n == host),
            Hosts::Public => true,
        })
    }

    /// GET `url`.
    pub async fn get(&self, url: &str, req: Req<'_>) -> Result<Reply, Refusal> {
        self.send(url, req).await
    }

    /// Sends `req` to `url`: refused unless the host is declared (and, for
    /// the public internet, every address it resolves to is public), read
    /// whole under the service's limit.
    pub async fn send(&self, url: &str, req: Req<'_>) -> Result<Reply, Refusal> {
        let Ok(u) = url::Url::parse(url) else {
            return Err(Refusal::Outside(REFUSED_HOST));
        };
        if !matches!(u.scheme(), "http" | "https") {
            return Err(Refusal::Outside(REFUSED_HOST));
        }
        let Some(svc) = self.service(&u) else {
            return Err(Refusal::Outside(REFUSED_HOST));
        };
        super::cx::not_holding(&self.rows, "an outside call");
        let name = || Slot::Words(Words::new(svc.component));
        let mut builder = reqwest::Client::builder()
            .no_proxy()
            .redirect(reqwest::redirect::Policy::none())
            .connect_timeout(Duration::from_secs(5))
            .timeout(Duration::from_secs(svc.secs.max(1)));
        if matches!(svc.hosts, Hosts::Public) {
            // Every address the name resolves to must be public, and the
            // client connects to those addresses only (no second lookup).
            let host = u.host_str().unwrap_or_default().to_string();
            let port = u.port_or_known_default().unwrap_or(443);
            let addrs: Vec<SocketAddr> = match host.parse::<IpAddr>() {
                Ok(ip) => vec![SocketAddr::new(ip, port)],
                Err(_) => tokio::net::lookup_host((host.as_str(), port))
                    .await
                    .map_err(|_| Refusal::Outside(Words::fill(UNREACHABLE, vec![name()])))?
                    .collect(),
            };
            let bare = host.trim_start_matches('[').trim_end_matches(']');
            if addrs.is_empty() || addrs.iter().any(|a| !public(a.ip())) {
                return Err(Refusal::Outside(NOT_PUBLIC));
            }
            if bare.parse::<IpAddr>().is_err() {
                builder = builder.resolve_to_addrs(&host, &addrs);
            }
        }
        let client = builder
            .build()
            .map_err(|_| Refusal::Outside(Words::fill(UNREACHABLE, vec![name()])))?;
        let mut rb = match req.json {
            Some(body) => client.post(u.clone()).json(body),
            None => client.get(u.clone()),
        };
        if let Some(t) = req.bearer {
            rb = rb.bearer_auth(t.expose());
        }
        if let Some((h, v)) = req.key_header {
            rb = rb.header(h, v.expose());
        }
        let resp = rb
            .send()
            .await
            .map_err(|_| Refusal::Outside(Words::fill(UNREACHABLE, vec![name()])))?;
        let status = resp.status().as_u16();
        match read(resp, svc.reply_max).await {
            Ok(body) => Ok(Reply { status, body }),
            Err(ReadFailed::TooLarge) => Err(Refusal::Outside(Words::fill(
                TOO_LARGE,
                vec![name(), Slot::Num(svc.reply_max as i64)],
            ))),
            Err(ReadFailed::Broken) => Err(Refusal::Outside(Words::fill(BROKEN, vec![name()]))),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn v4(a: u8, b: u8, c: u8, d: u8) -> IpAddr {
        IpAddr::V4(Ipv4Addr::new(a, b, c, d))
    }

    #[test]
    fn home_network_addresses_are_not_public() {
        // L-EGR-020
        for ip in [
            v4(10, 0, 0, 1),
            v4(172, 16, 5, 4),
            v4(192, 168, 1, 1),
            v4(127, 0, 0, 1),
            v4(169, 254, 169, 254),
            v4(100, 100, 100, 100),
            v4(100, 64, 0, 1),
            v4(0, 0, 0, 0),
            v4(0, 1, 2, 3),
            v4(255, 255, 255, 255),
            v4(224, 0, 0, 1),
            v4(192, 0, 2, 1),
            v4(198, 18, 0, 1),
            v4(240, 0, 0, 1),
        ] {
            assert!(!public(ip), "{ip} must be refused");
        }
        for s in [
            "::1",
            "::",
            "fc00::1",
            "fd7a:115c:a1e0::1",
            "fe80::1",
            "::ffff:192.168.1.1",
            "::ffff:127.0.0.1",
            "2001:db8::1",
            "64:ff9b::a00:1",
            "2002:a00:1::1",
            "ff02::1",
            "::127.0.0.1",
            "::10.0.0.1",
        ] {
            assert!(!public(s.parse().unwrap()), "{s} must be refused");
        }
        for s in [
            "93.184.216.34",
            "1.1.1.1",
            "100.128.0.1",
            "2606:4700::1111",
            "::ffff:8.8.8.8",
        ] {
            assert!(public(s.parse().unwrap()), "{s}");
        }
    }
}
