//! The ways out that `sesh.toml` decides (specs/073, ADR 0071), written
//! to `compose/ways-out.yaml`: what ntfy's proxy opens (its upstream push
//! relay, or nothing), the home's own addresses each proxy refuses, and,
//! in a household, `router-out`, the router's one way to the inference
//! server. Pure but for one lookup: an https server on another machine's
//! name, once, when `sesh up` writes the file (specs/084).
//!
//! The router itself is on internal networks only. Its config names
//! `router-out` in place of the inference server, on the server's own
//! port, and `router-out` forwards to the server as `sesh.toml` names it.
//! The host keeps its name, `host.docker.internal`: `router-out` carries
//! it as an alias on the router's side and looks it up in its own hosts
//! file (Docker's DNS would give its own alias back), so a server that
//! checks the `Host` header, as Ollama does on loopback, sees what it saw
//! before. An https server on another machine keeps its name the same
//! way, so the router checks its certificate, but `router-out` forwards
//! to the address `sesh up` found for it (specs/084, #197).

use crate::up::compose::LOGGING;
use std::net::{IpAddr, Ipv4Addr, ToSocketAddrs};

use anyhow::{Context, Result, bail};

use crate::config::Config;
use sesh_core::layout::{PROXY_PORT, ROUTER_EGRESS_NETWORK, ROUTER_OUT, ROUTER_OUT_NETWORK};

pub const FILE: &str = "ways-out.yaml";

/// The stack's name for the machine it runs on.
const HOST: &str = crate::setup::probe::HOST_FROM_STACK;

/// An address split into its parts: scheme, host, port and the rest.
struct Address<'a> {
    scheme: &'a str,
    host: &'a str,
    port: u16,
    path: &'a str,
}

fn split(url: &str) -> Option<Address<'_>> {
    let (scheme, rest) = url.split_once("://")?;
    let end = rest.find(['/', '?', '#']).unwrap_or(rest.len());
    let (authority, path) = rest.split_at(end);
    if authority.contains('@') || authority.starts_with('[') {
        return None;
    }
    let (host, port) = match authority.rsplit_once(':') {
        Some((h, p)) => (h, p.parse::<u16>().ok().filter(|p| *p != 0)?),
        None => (
            authority,
            match scheme {
                "http" => 80,
                "https" => 443,
                _ => return None,
            },
        ),
    };
    let host_ok = !host.is_empty()
        && host
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '.');
    host_ok.then_some(Address {
        scheme,
        host,
        port,
        path,
    })
}

/// The router's forwarder to the inference server.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RouterOut {
    /// The inference server, as `sesh.toml` names it.
    pub host: String,
    pub port: u16,
    /// The address the router's config gives in its place.
    pub api_base: String,
    /// The name `router-out` carries on the router's side, if it keeps one.
    pub alias: Option<String>,
    /// `router-out` forwards to the address `host` had when `sesh up` ran,
    /// not to its name (an https server on another machine, specs/084).
    pub pin: bool,
}

/// Where `base_url` is reached from the router: through `router-out`, on
/// the same port. The host keeps its name, and so does an https server
/// on another machine (its certificate names it), which `router-out`
/// reaches at its address as `sesh up` found it; an http server is named
/// `router-out`. An https server by its address, or an IPv6 address, is
/// refused.
pub fn router_out(base_url: &str) -> Result<RouterOut> {
    let Some(a) = split(base_url.trim()) else {
        bail!(
            "inference.base_url {base_url:?} isn't an http address with a host name or IPv4 address (specs/073)"
        );
    };
    let host = a.host.to_ascii_lowercase();
    if host == HOST {
        return Ok(RouterOut {
            host,
            port: a.port,
            api_base: base_url.trim().to_string(),
            alias: Some(HOST.to_string()),
            pin: false,
        });
    }
    match a.scheme {
        "http" => Ok(RouterOut {
            host,
            port: a.port,
            api_base: format!("http://{ROUTER_OUT}:{}{}", a.port, a.path),
            alias: None,
            pin: false,
        }),
        "https" if host.parse::<Ipv4Addr>().is_err() => Ok(RouterOut {
            alias: Some(host.clone()),
            host,
            port: a.port,
            api_base: base_url.trim().to_string(),
            pin: true,
        }),
        _ => bail!(
            "inference.base_url {base_url:?}: the router reaches an https inference server on another machine by the name its certificate gives, not by its address (specs/084); give its name, or its http address"
        ),
    }
}

/// The household's forwarder, or none in stub mode (the stub, or the
/// test-only inference stack, is on the router's own networks).
pub fn household_router_out(config: &Config) -> Result<Option<RouterOut>> {
    if crate::init::is_stub(config) {
        return Ok(None);
    }
    router_out(&config.inference.base_url).map(Some)
}

/// `config` as the router runs it: the inference server reached through
/// `router-out`.
pub fn routed(config: &Config) -> Result<Config> {
    let mut c = config.clone();
    if let Some(r) = household_router_out(config)? {
        c.inference.base_url = r.api_base;
    }
    Ok(c)
}

/// What ntfy's proxy opens: its upstream's host and port, or `none` (no
/// upstream, and always in stub mode).
pub fn ntfy_out(config: &Config) -> Result<String> {
    let url = config.ntfy.upstream_base_url.trim();
    if crate::init::is_stub(config) || url.is_empty() {
        return Ok("none".into());
    }
    match split(url) {
        Some(a) if a.scheme == "https" => Ok(format!("{}:{}", a.host.to_ascii_lowercase(), a.port)),
        _ => bail!(
            "ntfy.upstream_base_url {url:?} isn't an https address with a host name (specs/073)"
        ),
    }
}

/// A proxy's command: what it opens, after one `--own` for each of the
/// home's own addresses (specs/081 FR-002), which it refuses as the
/// gateway does.
fn proxy_command(config: &Config, opens: &[String]) -> String {
    let own: String = config
        .gateway
        .own_addresses
        .iter()
        .map(|ip| format!("\"--own\", \"{ip}\", "))
        .collect();
    let opens: Vec<String> = opens.iter().map(|o| format!("\"{o}\"")).collect();
    format!(
        "    command: [\"proxy\", \"{PROXY_PORT}\", {own}{}]\n",
        opens.join(", ")
    )
}

/// What SearXNG's way out opens: its engines' domains only, each public
/// (specs/083, #198).
fn searxng_out(config: &Config) -> Vec<String> {
    config
        .searxng
        .domains()
        .into_iter()
        .map(|d| format!("public:{d}"))
        .collect()
}

/// A name's addresses, as the machine `sesh up` runs on finds them.
fn look_up(name: &str, port: u16) -> Result<Vec<IpAddr>> {
    Ok((name, port).to_socket_addrs()?.map(|a| a.ip()).collect())
}

/// The address `router-out` forwards to for `name`: its first IPv4
/// address (sesh's networks have none of IPv6), and never one that is
/// `router-out` itself, nobody's, or the cloud's metadata service.
fn pinned(
    name: &str,
    port: u16,
    resolve: &dyn Fn(&str, u16) -> Result<Vec<IpAddr>>,
) -> Result<Ipv4Addr> {
    let found = resolve(name, port)
        .with_context(|| format!("looking up the inference server {name} (specs/084)"))?;
    let Some(ip) = found.into_iter().find_map(|ip| match ip {
        IpAddr::V4(v4) => Some(v4),
        IpAddr::V6(_) => None,
    }) else {
        bail!("the inference server {name} has no IPv4 address (specs/084)");
    };
    if ip.is_loopback()
        || ip.is_unspecified()
        || ip.is_link_local()
        || ip.is_multicast()
        || ip.is_broadcast()
    {
        bail!(
            "the inference server {name} is at {ip}, which the router can't reach as another machine (specs/084)"
        );
    }
    Ok(ip)
}

/// `compose/ways-out.yaml`.
pub fn overlay(config: &Config) -> Result<String> {
    overlay_with(config, &look_up)
}

/// `compose/ways-out.yaml`, an https server's name looked up by `resolve`.
fn overlay_with(
    config: &Config,
    resolve: &dyn Fn(&str, u16) -> Result<Vec<IpAddr>>,
) -> Result<String> {
    let mut out = format!(
        "# Generated by `sesh up` from sesh.toml (specs/073). Do not edit.\nservices:\n  ntfy-out:\n{}",
        proxy_command(config, &[ntfy_out(config)?])
    );
    let Some(r) = household_router_out(config)? else {
        // A stub stack's other proxies keep compose.yaml's commands (its
        // relaxed `feeds-out` opens the fake publisher too).
        return Ok(out);
    };
    out.push_str(&format!(
        "  searxng-out:\n{}",
        proxy_command(config, &searxng_out(config))
    ));
    out.push_str(&format!(
        "  feeds-out:\n{}",
        proxy_command(config, &["public".into()])
    ));
    let port = r.port;
    let target = if r.pin {
        pinned(&r.host, port, resolve)?.to_string()
    } else {
        r.host.clone()
    };
    // The host by the stack's name for it: Docker gives `router-out` the
    // host's address for that name, as it gave the router before, and
    // the router finds `router-out` by that name.
    let (extra_hosts, networks) = match &r.alias {
        // An https server's name: `router-out` carries it, and forwards to
        // its address, so it needs no hosts entry.
        Some(alias) if r.pin => (
            String::new(),
            format!(
                "    networks:\n      {ROUTER_OUT_NETWORK}:\n        aliases: [{alias}]\n      {ROUTER_EGRESS_NETWORK}: {{}}\n"
            ),
        ),
        Some(alias) => (
            format!("    extra_hosts:\n      - \"{alias}:host-gateway\"\n"),
            format!(
                "    networks:\n      {ROUTER_OUT_NETWORK}:\n        aliases: [{alias}]\n      {ROUTER_EGRESS_NETWORK}: {{}}\n"
            ),
        ),
        None => (
            String::new(),
            format!("    networks: [{ROUTER_OUT_NETWORK}, {ROUTER_EGRESS_NETWORK}]\n"),
        ),
    };
    out.push_str(&format!(
        "  {ROUTER_OUT}:\n    image: ${{SESH_GATEWAY_IMAGE:-sesh-gateway:dev}}\n{LOGGING}    command: [\"forward\", \"{port}\", \"{}:{port}\"]\n{extra_hosts}{networks}    read_only: true\n    cap_drop: [ALL]\n    security_opt: [\"no-new-privileges:true\"]\n    mem_limit: 64m\n    pids_limit: 64\n    healthcheck:\n      test: [\"CMD-SHELL\", \"bash -c 'exec 3<>/dev/tcp/127.0.0.1/{port}'\"]\n      interval: 5s\n      timeout: 5s\n      retries: 20\n      start_period: 30s\n      start_interval: 1s\n    restart: unless-stopped\n",
        target
    ));
    out.push_str(&format!(
        "  litellm:\n    networks: [{ROUTER_OUT_NETWORK}]\n    depends_on:\n      {ROUTER_OUT}:\n        condition: service_started\n"
    ));
    out.push_str(&format!(
        "networks:\n{}  {ROUTER_EGRESS_NETWORK}: {{}}\n",
        crate::up::compose::internal_network(ROUTER_OUT_NETWORK)
    ));
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// SearXNG's way out for the default engines (specs/083, #198).
    const SEARXNG_DEFAULT: &str =
        "\"public:brave.com\", \"public:duckduckgo.com\", \"public:wikipedia.org\"";

    #[test]
    fn compose_yaml_opens_the_default_engines_domains() {
        // A stub stack keeps compose.yaml's command: the same as `sesh up`
        // writes for the default engines.
        let y = crate::up::compose::COMPOSE_YAML;
        let line = format!(
            "  searxng-out:\n    <<: *proxy\n    logging: *logging\n    command: [\"proxy\", \"3128\", {SEARXNG_DEFAULT}]\n"
        );
        assert!(y.contains(&line), "compose.yaml's searxng-out isn't {line}");
    }

    #[test]
    fn the_router_reaches_the_inference_server_through_its_forwarder() {
        // The host keeps its name, which `router-out` carries.
        let r = router_out("http://host.docker.internal:11434/v1").unwrap();
        assert_eq!(r.host, "host.docker.internal");
        assert_eq!(r.port, 11434);
        assert_eq!(r.api_base, "http://host.docker.internal:11434/v1");
        assert_eq!(r.alias.as_deref(), Some("host.docker.internal"));
        let r = router_out("https://host.docker.internal/v1").unwrap();
        assert_eq!((r.port, r.alias.is_some()), (443, true));
        // Another machine is `router-out` to the router.
        let r = router_out("http://192.168.1.20/v1").unwrap();
        assert_eq!((r.host.as_str(), r.port), ("192.168.1.20", 80));
        assert_eq!(r.api_base, "http://router-out:80/v1");
        assert_eq!(r.alias, None);
        let r = router_out("http://GPU.lan:8000").unwrap();
        assert_eq!(
            (r.host.as_str(), r.api_base.as_str()),
            ("gpu.lan", "http://router-out:8000")
        );
        // An https server on another machine keeps its name, which
        // `router-out` carries, and is pinned to its address (specs/084,
        // #197): its certificate names it, and the router checks it.
        let r = router_out("https://GPU.example.org/v1").unwrap();
        assert_eq!((r.host.as_str(), r.port), ("gpu.example.org", 443));
        assert_eq!(r.api_base, "https://GPU.example.org/v1");
        assert_eq!(r.alias.as_deref(), Some("gpu.example.org"));
        assert!(r.pin);
        assert!(!router_out("http://gpu.lan:8000").unwrap().pin);
        assert!(!router_out("https://host.docker.internal/v1").unwrap().pin);
        for bad in [
            // A certificate names a host, not an address.
            "https://192.168.1.20/v1",
            "http://[fd00::1]:8000/v1",
            "http://user@gpu.lan/v1",
            "gpu.lan:8000",
            "http://gpu.lan:0/v1",
            "http://gpu lan/v1",
        ] {
            assert!(router_out(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn a_household_router_config_names_only_its_forwarder() {
        let c = Config::new("http://192.168.1.20:8000/v1", "m");
        let routed = routed(&c).unwrap();
        assert_eq!(routed.inference.base_url, "http://router-out:8000/v1");
        let y = crate::render::litellm_config(&routed);
        assert!(y.contains("api_base: \"http://router-out:8000/v1\""), "{y}");
        assert!(!y.contains("192.168.1.20"), "{y}");
        // The host by its name, which is `router-out`'s on the router's side.
        let c = Config::new("http://host.docker.internal:8000/v1", "m");
        assert_eq!(routed_url(&c), "http://host.docker.internal:8000/v1");
        // A stub stack's router reaches the stub directly.
        let stub = Config::new(crate::init::STUB_URL, "stub-model");
        assert_eq!(routed_url(&stub), crate::init::STUB_URL);
    }

    #[test]
    fn the_proxies_know_the_homes_own_addresses() {
        // specs/081 FR-002 (F25): each proxy refuses the home's own
        // addresses, as the gateway does.
        let mut c = Config::new("http://host.docker.internal:8000/v1", "m");
        let y = overlay(&c).unwrap();
        for (svc, opens) in [
            ("ntfy-out", "\"ntfy.sh:443\""),
            ("searxng-out", SEARXNG_DEFAULT),
            ("feeds-out", "\"public\""),
        ] {
            assert!(
                y.contains(&format!(
                    "  {svc}:\n    command: [\"proxy\", \"3128\", {opens}]\n"
                )),
                "{svc}: {y}"
            );
        }
        c.gateway.own_addresses =
            vec!["192.0.3.7".parse().unwrap(), "2001:db8::7".parse().unwrap()];
        let y = overlay(&c).unwrap();
        for (svc, opens) in [
            ("ntfy-out", "\"ntfy.sh:443\""),
            ("searxng-out", SEARXNG_DEFAULT),
            ("feeds-out", "\"public\""),
        ] {
            assert!(
                y.contains(&format!(
                    "  {svc}:\n    command: [\"proxy\", \"3128\", \"--own\", \"192.0.3.7\", \"--own\", \"2001:db8::7\", {opens}]\n"
                )),
                "{svc}: {y}"
            );
        }
        // Other engines, other domains (specs/083, #198).
        c.searxng.engines = vec!["mojeek".into(), "wikipedia".into()];
        let y = overlay(&c).unwrap();
        assert!(
            y.contains("\"2001:db8::7\", \"public:mojeek.com\", \"public:wikipedia.org\"]\n"),
            "{y}"
        );
        // A stub stack: ntfy's proxy only; the others keep compose.yaml's
        // commands, and its relaxed `feeds-out` the fake publisher.
        let mut stub = Config::new(crate::init::STUB_URL, "stub-model");
        stub.gateway.own_addresses = vec!["192.0.3.7".parse().unwrap()];
        let y = overlay(&stub).unwrap();
        assert!(
            y.contains("  ntfy-out:\n    command: [\"proxy\", \"3128\", \"--own\", \"192.0.3.7\", \"none\"]\n"),
            "{y}"
        );
        assert!(
            !y.contains("searxng-out") && !y.contains("feeds-out"),
            "{y}"
        );
    }

    fn routed_url(c: &Config) -> String {
        routed(c).unwrap().inference.base_url
    }

    #[test]
    fn the_overlay_opens_ntfys_upstream_and_the_inference_server_only() {
        let mut c = Config::new("http://host.docker.internal:8000/v1", "m");
        let y = overlay(&c).unwrap();
        assert!(
            y.contains("  ntfy-out:\n    command: [\"proxy\", \"3128\", \"ntfy.sh:443\"]\n"),
            "{y}"
        );
        assert!(
            y.contains("    command: [\"forward\", \"8000\", \"host.docker.internal:8000\"]\n"),
            "{y}"
        );
        assert!(
            y.contains("      - \"host.docker.internal:host-gateway\"\n"),
            "{y}"
        );
        assert!(
            y.contains("    networks:\n      router-out:\n        aliases: [host.docker.internal]\n      router-egress: {}\n"),
            "{y}"
        );
        assert!(
            y.contains("  litellm:\n    networks: [router-out]\n"),
            "{y}"
        );
        assert!(y.contains("  router-out:\n    internal: true\n"), "{y}");
        assert!(y.contains("  router-egress: {}\n"), "{y}");
        assert!(
            y.contains("/dev/tcp/127.0.0.1/8000"),
            "its health check is on its port"
        );
        // Another machine: no name for the host.
        c.inference.base_url = "http://192.168.1.20:8080/v1".into();
        c.ntfy.upstream_base_url = String::new();
        let y = overlay(&c).unwrap();
        assert!(y.contains("\"proxy\", \"3128\", \"none\"]"), "{y}");
        assert!(
            y.contains("\"forward\", \"8080\", \"192.168.1.20:8080\"]"),
            "{y}"
        );
        assert!(
            y.contains("    networks: [router-out, router-egress]\n"),
            "{y}"
        );
        assert!(!y.contains("host-gateway") && !y.contains("aliases"), "{y}");
        // An https server by its address is refused, not reached around
        // the forwarder.
        c.inference.base_url = "https://192.168.1.20/v1".into();
        assert!(overlay(&c).is_err());
        c.inference.base_url = "http://gpu.lan:8000/v1".into();
        c.ntfy.upstream_base_url = "http://ntfy.example.org".into();
        assert!(overlay(&c).is_err(), "ntfy's upstream is https");
        // Stub mode: no forwarder, and ntfy's proxy opens nothing.
        let stub = Config::new(crate::init::STUB_URL, "stub-model");
        let y = overlay(&stub).unwrap();
        assert!(!y.contains("router-out"), "{y}");
        assert!(y.contains("\"proxy\", \"3128\", \"none\"]"), "{y}");
    }

    /// A lookup that answers from a fixed list, as `sesh up`'s would.
    fn answers(name: &str, _port: u16) -> Result<Vec<std::net::IpAddr>> {
        Ok(match name {
            "gpu.example.org" => vec!["2001:db8::9".parse()?, "203.0.113.9".parse()?],
            "loop.example.org" => vec!["127.0.0.1".parse()?],
            "meta.example.org" => vec!["169.254.169.254".parse()?],
            "six.example.org" => vec!["2001:db8::9".parse()?],
            _ => bail!("no such host"),
        })
    }

    #[test]
    fn an_https_server_elsewhere_is_reached_at_the_address_sesh_up_found() {
        // specs/084 (#197): `router-out` forwards to the server's address,
        // looked up once, and carries its name on the router's side; the
        // router's config keeps the name, so the certificate is checked.
        let c = Config::new("https://gpu.example.org:8443/v1", "m");
        let routed = routed(&c).unwrap();
        assert_eq!(routed.inference.base_url, "https://gpu.example.org:8443/v1");
        let y = overlay_with(&c, &answers).unwrap();
        assert!(
            y.contains("    command: [\"forward\", \"8443\", \"203.0.113.9:8443\"]\n"),
            "{y}"
        );
        assert!(
            y.contains("    networks:\n      router-out:\n        aliases: [gpu.example.org]\n      router-egress: {}\n"),
            "{y}"
        );
        assert!(!y.contains("extra_hosts"), "it needs no hosts entry: {y}");
        // No usable address: refused, saying why.
        for (name, why) in [
            ("nowhere.example.org", "no such host"),
            ("loop.example.org", "127.0.0.1"),
            ("meta.example.org", "169.254.169.254"),
            ("six.example.org", "no IPv4 address"),
        ] {
            let c = Config::new(&format!("https://{name}/v1"), "m");
            let e = format!("{:#}", overlay_with(&c, &answers).unwrap_err());
            assert!(e.contains(why), "{name}: {e}");
        }
        // Nothing else is looked up.
        let none = |_: &str, _: u16| -> Result<Vec<std::net::IpAddr>> { bail!("looked up") };
        for url in ["http://gpu.lan:8000/v1", "https://host.docker.internal/v1"] {
            overlay_with(&Config::new(url, "m"), &none).unwrap();
        }
        overlay_with(&Config::new(crate::init::STUB_URL, "stub-model"), &none).unwrap();
    }
}
