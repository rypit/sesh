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
use std::collections::BTreeMap;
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

/// The home's own addresses on the internet (`[gateway] own_addresses`,
/// specs/072 FR-006): not public here, so nothing that keeps to the
/// public internet reaches the router's outside face.
static OWN: std::sync::RwLock<Vec<IpAddr>> = std::sync::RwLock::new(Vec::new());

/// Sets the home's own addresses, once at start.
pub fn set_own_addresses(own: &[IpAddr]) {
    let own = own.iter().map(|ip| ip.to_canonical()).collect();
    *OWN.write().unwrap_or_else(|p| p.into_inner()) = own;
}

/// Whether `ip` is on the public internet, and not the home's own
/// address there.
pub fn public(ip: IpAddr) -> bool {
    let own = OWN.read().unwrap_or_else(|p| p.into_inner());
    !own.contains(&ip.to_canonical()) && outside_home(ip)
}

fn outside_home(ip: IpAddr) -> bool {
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
                || (s[0] == 0x2001 && s[1] == 0x0000) // Teredo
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

/// The addresses `u`'s host is: itself when it is an address, else what
/// it resolves to; none when it has no host or resolves to none. With
/// [`public`], a feature checks an address it hands to a service that
/// fetches it (a feed's), which the gateway itself never fetches.
pub async fn addresses(u: &url::Url) -> Vec<IpAddr> {
    let port = u.port_or_known_default().unwrap_or(80);
    match u.host() {
        Some(url::Host::Ipv4(ip)) => vec![ip.into()],
        Some(url::Host::Ipv6(ip)) => vec![ip.into()],
        Some(url::Host::Domain(d)) => tokio::net::lookup_host((d, port))
            .await
            .map(|a| a.map(|s| s.ip()).collect())
            .unwrap_or_default(),
        None => vec![],
    }
}

/// Why a host can't be reached under the public-address rule.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Unpinned {
    /// Its name resolves to nothing.
    Unknown,
    /// One of its addresses is on the home network (or special).
    NotPublic,
}

/// The one public-address rule as a connection uses it (specs/010 R4,
/// specs/020 R2; ADR 0043 d8): the addresses `host` (a name, or an
/// address, bracketed or not) is, each of which must be public or, in a
/// test stack only, one of `allow`'s; the caller connects to exactly
/// these, never resolving again, so a name that changes its answer after
/// the check (DNS rebinding) reaches nothing new. A feature's way out to
/// the public internet (`Hosts::Public`) and the egress port that session
/// containers go out through (`core/egress.rs`) both use it.
pub async fn pinned(host: &str, port: u16, allow: &[IpAddr]) -> Result<Vec<SocketAddr>, Unpinned> {
    let bare = host.trim_start_matches('[').trim_end_matches(']');
    let addrs: Vec<SocketAddr> = match bare.parse::<IpAddr>() {
        Ok(ip) => vec![SocketAddr::new(ip, port)],
        Err(_) => tokio::net::lookup_host((bare, port))
            .await
            .map_err(|_| Unpinned::Unknown)?
            .collect(),
    };
    if addrs.is_empty() {
        return Err(Unpinned::Unknown);
    }
    if addrs
        .iter()
        .any(|a| !public(a.ip()) && !allow.contains(&a.ip()))
    {
        return Err(Unpinned::NotPublic);
    }
    Ok(addrs)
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
    /// Whether the service answered with success (2xx).
    pub fn success(&self) -> bool {
        (200..300).contains(&self.status)
    }

    /// The body as text, if it is UTF-8.
    pub fn text(&self) -> Option<&str> {
        std::str::from_utf8(&self.body).ok()
    }

    /// The body as JSON; `None` if it isn't.
    pub fn json(&self) -> Option<Value> {
        serde_json::from_slice(&self.body).ok()
    }
}

/// A request's method. With none given, a request is a GET, or a POST
/// when it carries a body.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Method {
    Get,
    Post,
    Put,
    Patch,
    Delete,
}

/// One part of a multipart form.
pub enum Part<'b> {
    /// A text field.
    Text(&'b str, &'b str),
    /// A file: its field, its name, its type and its bytes.
    File {
        field: &'b str,
        name: &'b str,
        mime: &'b str,
        bytes: &'b [u8],
    },
}

/// What a request carries besides its address.
#[derive(Default)]
pub struct Req<'b> {
    /// Its method: see [`Method`].
    pub method: Option<Method>,
    /// A JSON body.
    pub json: Option<&'b Value>,
    /// A multipart form's parts (in place of a JSON body).
    pub form: Option<&'b [Part<'b>]>,
    /// The feature's own credential, as a bearer token.
    pub bearer: Option<&'b SecretValue>,
    /// A credential in a header the service names.
    pub key_header: Option<(&'static str, &'b SecretValue)>,
    /// A user name and its password, as HTTP basic authentication.
    pub basic: Option<(&'b str, &'b SecretValue)>,
    /// Fixed headers a protocol needs (never a credential).
    pub headers: &'b [(&'static str, &'static str)],
}

impl Req<'_> {
    /// The method it is sent with.
    pub fn method(&self) -> Method {
        match self.method {
            Some(m) => m,
            None if self.json.is_some() || self.form.is_some() => Method::Post,
            None => Method::Get,
        }
    }
}

/// A feature's HTTP client: only its declared hosts.
pub struct Http<'a> {
    feature: &'static Feature,
    rows: super::data::Rows<'a>,
    /// The operator's addresses for services declared at one address.
    addresses: &'a BTreeMap<String, String>,
}

const REFUSED_HOST: Words =
    Words::new("That address is not one this feature may reach; nothing was sent.");
const REFUSED_PATH: Words =
    Words::new("That path is not one this feature may ask for; nothing was sent.");
const NOT_PUBLIC: Words =
    Words::new("That address is on a home or private network; nothing was sent.");
const BAD_PART: Words = Words::new("A file's type is not one that can be sent; nothing was sent.");
const TOO_LARGE: &str = "The reply from {} was larger than {} bytes; none of it was used.";
const UNREACHABLE: &str = "{} could not be reached.";
const BROKEN: &str = "{} sent a reply that could not be read.";

/// What every request says it is.
const USER_AGENT: &str = "sesh";

// ---------------------------------------------------------------------------
// The pace (ADR 0094)

/// The longest a request waits for its turn at a paced service.
pub const PACE_WAIT_MAX: Duration = Duration::from_secs(10);
const BUSY: &str = "{} is busy; nothing was asked. Try again in a minute.";

/// When each paced service may next be asked: one turn a gap, across
/// the install (a service's own rule, `Outside::gap_ms`).
#[derive(Default)]
pub struct Pace {
    next: std::collections::HashMap<&'static str, std::time::Instant>,
}

impl Pace {
    /// A turn at `component` for a request made at `now`, its turns
    /// `gap` apart: how long it waits for it, or `None` when the queue
    /// is longer than [`PACE_WAIT_MAX`] (no turn is taken then).
    pub fn slot(
        &mut self,
        component: &'static str,
        gap: Duration,
        now: std::time::Instant,
    ) -> Option<Duration> {
        let at = self
            .next
            .get(component)
            .copied()
            .filter(|t| *t > now)
            .unwrap_or(now);
        let wait = at - now;
        if wait > PACE_WAIT_MAX {
            return None;
        }
        self.next.insert(component, at + gap);
        Some(wait)
    }
}

/// The install's turns, one process.
static PACE: std::sync::LazyLock<std::sync::Mutex<Pace>> =
    std::sync::LazyLock::new(Default::default);

/// Whether a request to `svc` keeps its pace: it declares a gap and is
/// at its declared default address. An operator's own server, or a
/// test's fake, is not the public service whose rule the gap is.
fn paced(svc: &Declared, addresses: &BTreeMap<String, String>) -> bool {
    let Hosts::At(default) = svc.hosts else {
        return false;
    };
    svc.gap_ms > 0
        && addresses
            .get(svc.component)
            .is_none_or(|a| address(a) == address(default))
}

/// `s` as a service's address: `http` or `https`, a host, an optional
/// port and path, no login, query or fragment.
pub fn address(s: &str) -> Option<url::Url> {
    let u = url::Url::parse(s).ok()?;
    (matches!(u.scheme(), "http" | "https")
        && u.host_str().is_some_and(|h| !h.is_empty())
        && u.username().is_empty()
        && u.password().is_none()
        && u.query().is_none()
        && u.fragment().is_none())
    .then_some(u)
}

/// Whether `a` and `b` are the same scheme, host and port.
fn same_origin(a: &url::Url, b: &url::Url) -> bool {
    a.origin() == b.origin()
}

/// `path` (from `/`) under `base`: refused if it holds a query, a
/// fragment, a backslash, an encoded or literal dot segment, or would
/// land anywhere but under `base`'s own path.
fn under(base: &url::Url, path: &str) -> Option<url::Url> {
    if !path.starts_with('/')
        || path.contains(['?', '#', '\\'])
        || path.split('/').any(|seg| {
            let s = seg.to_ascii_lowercase().replace("%2e", ".");
            s == "." || s == ".."
        })
    {
        return None;
    }
    let root = base.path().trim_end_matches('/');
    let mut u = base.clone();
    u.set_path(&format!("{root}{path}"));
    (same_origin(&u, base) && u.path().starts_with(root)).then_some(u)
}

impl<'a> Http<'a> {
    pub(in crate::core) fn new(
        feature: &'static Feature,
        rows: super::data::Rows<'a>,
        addresses: &'a BTreeMap<String, String>,
    ) -> Http<'a> {
        Http {
            feature,
            rows,
            addresses,
        }
    }

    /// Where `svc`, declared at one address, is: the operator's address
    /// for it, else its declared one.
    fn at(&self, svc: &Declared) -> Option<url::Url> {
        let Hosts::At(default) = svc.hosts else {
            return None;
        };
        address(
            self.addresses
                .get(svc.component)
                .map(String::as_str)
                .unwrap_or(default),
        )
    }

    /// The declared service that admits `url`: one at one address whose
    /// address has `url`'s scheme, host and port, else one on the public
    /// internet.
    fn service(&self, url: &url::Url) -> Option<&'static Declared> {
        let at = self
            .feature
            .reaches
            .outside
            .iter()
            .find(|o| self.at(o).is_some_and(|a| same_origin(&a, url)));
        at.or_else(|| {
            self.feature
                .reaches
                .outside
                .iter()
                .find(|o| matches!(o.hosts, Hosts::Public))
        })
    }

    /// GET `url`.
    pub async fn get(&self, url: &str, req: Req<'_>) -> Result<Reply, Refusal> {
        self.send(url, req).await
    }

    /// GET `path` (from `/`, under its address's own path) with `query` on
    /// `component`, a service this feature declares at one address
    /// (`Hosts::At`). The query's values are encoded here, so nothing in
    /// them can become another parameter. A path that would leave the
    /// address (a dot segment, a query, a fragment) is refused unsent.
    pub async fn call(
        &self,
        component: &str,
        path: &str,
        query: &[(&str, &str)],
        req: Req<'_>,
    ) -> Result<Reply, Refusal> {
        let Some(svc) = self
            .feature
            .reaches
            .outside
            .iter()
            .find(|o| o.component == component)
        else {
            return Err(Refusal::Outside(REFUSED_HOST));
        };
        let Some(base) = self.at(svc) else {
            return Err(Refusal::Outside(REFUSED_HOST));
        };
        let Some(mut u) = under(&base, path) else {
            return Err(Refusal::Outside(REFUSED_PATH));
        };
        if !query.is_empty() {
            u.query_pairs_mut().extend_pairs(query);
        }
        self.request(svc, u, req).await
    }

    /// Sends `req` to `url`: refused unless the host is declared (and, for
    /// the public internet, every address it resolves to is public), read
    /// whole under the service's limit.
    pub async fn send(&self, url: &str, req: Req<'_>) -> Result<Reply, Refusal> {
        let Ok(u) = url::Url::parse(url) else {
            return Err(Refusal::Outside(REFUSED_HOST));
        };
        if !matches!(u.scheme(), "http" | "https") || u.host_str().is_none() {
            return Err(Refusal::Outside(REFUSED_HOST));
        }
        let Some(svc) = self.service(&u) else {
            return Err(Refusal::Outside(REFUSED_HOST));
        };
        self.request(svc, u, req).await
    }

    async fn request(&self, svc: &Declared, u: url::Url, req: Req<'_>) -> Result<Reply, Refusal> {
        super::cx::not_holding(&self.rows, "an outside call");
        let name = || Slot::Words(Words::new(svc.component));
        if paced(svc, self.addresses) {
            let wait = PACE
                .lock()
                .unwrap_or_else(|p| p.into_inner())
                .slot(
                    svc.component,
                    Duration::from_millis(svc.gap_ms),
                    std::time::Instant::now(),
                )
                .ok_or_else(|| Refusal::Outside(Words::fill(BUSY, vec![name()])))?;
            if !wait.is_zero() {
                tokio::time::sleep(wait).await;
            }
        }
        let mut builder = reqwest::Client::builder()
            .no_proxy()
            .user_agent(USER_AGENT)
            .redirect(reqwest::redirect::Policy::none())
            .connect_timeout(Duration::from_secs(5))
            .timeout(Duration::from_secs(svc.secs.max(1)));
        if matches!(svc.hosts, Hosts::Public) {
            // Every address the name resolves to must be public, and the
            // client connects to those addresses only (no second lookup).
            let host = u.host_str().unwrap_or_default().to_string();
            let port = u.port_or_known_default().unwrap_or(443);
            let bare = host.trim_start_matches('[').trim_end_matches(']');
            let addrs = match pinned(&host, port, &[]).await {
                Ok(a) => a,
                Err(Unpinned::Unknown) => {
                    return Err(Refusal::Outside(Words::fill(UNREACHABLE, vec![name()])));
                }
                Err(Unpinned::NotPublic) => return Err(Refusal::Outside(NOT_PUBLIC)),
            };
            if bare.parse::<IpAddr>().is_err() {
                builder = builder.resolve_to_addrs(&host, &addrs);
            }
        }
        let client = builder
            .build()
            .map_err(|_| Refusal::Outside(Words::fill(UNREACHABLE, vec![name()])))?;
        let method = match req.method() {
            Method::Get => reqwest::Method::GET,
            Method::Post => reqwest::Method::POST,
            Method::Put => reqwest::Method::PUT,
            Method::Patch => reqwest::Method::PATCH,
            Method::Delete => reqwest::Method::DELETE,
        };
        let mut rb = client.request(method, u);
        if let Some(body) = req.json {
            rb = rb.json(body);
        } else if let Some(parts) = req.form {
            let mut form = reqwest::multipart::Form::new();
            for p in parts {
                form = match p {
                    Part::Text(k, v) => form.text(k.to_string(), v.to_string()),
                    Part::File {
                        field,
                        name,
                        mime,
                        bytes,
                    } => {
                        let part = reqwest::multipart::Part::bytes(bytes.to_vec())
                            .file_name(name.to_string())
                            .mime_str(mime)
                            .map_err(|_| Refusal::Outside(BAD_PART))?;
                        form.part(field.to_string(), part)
                    }
                };
            }
            rb = rb.multipart(form);
        }
        for (k, v) in req.headers {
            rb = rb.header(*k, *v);
        }
        if let Some(t) = req.bearer {
            rb = rb.bearer_auth(t.expose());
        }
        if let Some((h, v)) = req.key_header {
            rb = rb.header(h, v.expose());
        }
        if let Some((user, password)) = req.basic {
            rb = rb.basic_auth(user, Some(password.expose()));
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

    #[test]
    fn a_paced_service_is_asked_once_a_gap_and_a_long_queue_is_refused() {
        // specs/098 FR-007 (ADR 0094 d3): the first request goes at once,
        // the next waits out the rest of the gap, each after that a gap
        // more; a turn more than ten seconds away is refused, and leaves
        // the queue as it was. Each service has its own turn.
        let mut pace = Pace::default();
        let t0 = std::time::Instant::now();
        let gap = Duration::from_secs(1);
        assert_eq!(pace.slot("osrm", gap, t0), Some(Duration::ZERO));
        let soon = t0 + Duration::from_millis(300);
        assert_eq!(
            pace.slot("osrm", gap, soon),
            Some(Duration::from_millis(700))
        );
        assert_eq!(
            pace.slot("osrm", gap, soon),
            Some(Duration::from_millis(1700))
        );
        assert_eq!(pace.slot("nominatim", gap, soon), Some(Duration::ZERO));
        // After the gap, at once again.
        let later = t0 + Duration::from_secs(5);
        assert_eq!(pace.slot("osrm", gap, later), Some(Duration::ZERO));
        // Eleven queued: the twelfth would wait past ten seconds.
        let mut pace = Pace::default();
        for i in 0..=10 {
            assert_eq!(pace.slot("osrm", gap, t0), Some(gap * i), "{i}");
        }
        assert_eq!(pace.slot("osrm", gap, t0), None);
        assert_eq!(pace.slot("osrm", gap, t0), None);
        assert_eq!(
            pace.slot("osrm", gap, t0 + Duration::from_secs(2)),
            Some(Duration::from_secs(9))
        );
    }

    #[test]
    fn only_a_public_services_own_address_is_paced() {
        // ADR 0094 d3: the gap is the public service's rule. An operator's
        // own server, or a test's fake, is not paced; a service with no
        // gap never is.
        const NOMINATIM_LIKE: Declared = Declared {
            component: "paced",
            hosts: Hosts::At("https://maps.example"),
            reply_max: 1,
            secs: 1,
            gap_ms: 1000,
            tools: &[],
            services: &[],
        };
        const UNPACED: Declared = Declared {
            component: "free",
            hosts: Hosts::At("https://free.example"),
            reply_max: 1,
            secs: 1,
            gap_ms: 0,
            tools: &[],
            services: &[],
        };
        let none = BTreeMap::new();
        assert!(paced(&NOMINATIM_LIKE, &none));
        assert!(!paced(&UNPACED, &none));
        let elsewhere = BTreeMap::from([("paced".to_string(), "http://fake:8080".to_string())]);
        assert!(!paced(&NOMINATIM_LIKE, &elsewhere));
        // Named at its own address by the operator: still the public one.
        let same = BTreeMap::from([("paced".to_string(), "https://maps.example/".to_string())]);
        assert!(paced(&NOMINATIM_LIKE, &same));
    }

    fn v4(a: u8, b: u8, c: u8, d: u8) -> IpAddr {
        IpAddr::V4(Ipv4Addr::new(a, b, c, d))
    }

    #[test]
    fn the_homes_own_address_on_the_internet_is_not_public() {
        // specs/072 FR-006 (threat model F25): the router's outside face
        // is refused like the home network, also as an IPv4-mapped IPv6.
        let own = v4(192, 0, 3, 7);
        assert!(public(own));
        set_own_addresses(&[own]);
        assert!(!public(own));
        assert!(!public("::ffff:192.0.3.7".parse().unwrap()));
        assert!(public(v4(192, 0, 3, 8)));
        set_own_addresses(&[]);
        assert!(public(own));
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
            // Teredo (2001:0000::/32), its server and client in it (F25)
            "2001:0:4136:e378:8000:63bf:3fff:fdd2",
            "2001::1",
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
            "2001:4860:4860::8888",
            "2001:1::1",
            "::ffff:8.8.8.8",
        ] {
            assert!(public(s.parse().unwrap()), "{s}");
        }
    }
}
