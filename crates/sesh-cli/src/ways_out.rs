//! The ways out that `sesh.toml` decides (specs/073, ADR 0071), written
//! to `compose/ways-out.yaml`: what ntfy's proxy opens (its upstream push
//! relay, or nothing), the home's own addresses each proxy refuses, and,
//! in a household, `router-out`, the router's one way to the inference
//! server. Pure: no I/O.
//!
//! The router itself is on internal networks only. Its config names
//! `router-out` in place of the inference server, on the server's own
//! port, and `router-out` forwards to the server as `sesh.toml` names it.
//! The host keeps its name, `host.docker.internal`: `router-out` carries
//! it as an alias on the router's side and looks it up in its own hosts
//! file (Docker's DNS would give its own alias back), so a server that
//! checks the `Host` header, as Ollama does on loopback, sees what it saw
//! before.

use anyhow::{Result, bail};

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
}

/// Where `base_url` is reached from the router: through `router-out`, on
/// the same port. The host keeps its name; any other server is named
/// `router-out`, so only over plain http (an https server's certificate
/// names it, not `router-out`). An IPv6 address has no route here.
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
        });
    }
    if a.scheme != "http" {
        bail!(
            "inference.base_url {base_url:?}: the router reaches an inference server on another machine only over plain http, through its forwarder (specs/073, ADR 0071); give its http address"
        );
    }
    Ok(RouterOut {
        host,
        port: a.port,
        api_base: format!("http://{ROUTER_OUT}:{}{}", a.port, a.path),
        alias: None,
    })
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

/// `compose/ways-out.yaml`.
pub fn overlay(config: &Config) -> Result<String> {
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
    // The host by the stack's name for it: Docker gives `router-out` the
    // host's address for that name, as it gave the router before, and
    // the router finds `router-out` by that name.
    let (extra_hosts, networks) = match &r.alias {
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
        "  {ROUTER_OUT}:\n    image: ${{SESH_GATEWAY_IMAGE:-sesh-gateway:dev}}\n    command: [\"forward\", \"{port}\", \"{}:{port}\"]\n{extra_hosts}{networks}    read_only: true\n    cap_drop: [ALL]\n    security_opt: [\"no-new-privileges:true\"]\n    mem_limit: 64m\n    pids_limit: 64\n    healthcheck:\n      test: [\"CMD-SHELL\", \"bash -c 'exec 3<>/dev/tcp/127.0.0.1/{port}'\"]\n      interval: 5s\n      timeout: 5s\n      retries: 20\n      start_period: 30s\n      start_interval: 1s\n    restart: unless-stopped\n",
        r.host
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
            "  searxng-out:\n    <<: *proxy\n    command: [\"proxy\", \"3128\", {SEARXNG_DEFAULT}]\n"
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
        for bad in [
            "https://gpu.example.org/v1",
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
        // An https server is refused, not reached around the forwarder.
        c.inference.base_url = "https://gpu.example.org/v1".into();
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
}
