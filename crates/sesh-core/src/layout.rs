//! The network layout (specs/008-network-isolation/contracts/networks.md):
//! which networks exist, who is on each, and what each service listens on.
//! It is the one source of truth for the Compose files' unit test, the
//! doctor's `network-layout` check and the `network_stack` reachability
//! test. Executors (`exec-<agent>`, for an agent granted scripts) and Kiwix are added per install by
//! the generated overlay and checked by their own tests. Agent runtimes
//! (specs/009) are per install too, but their networks are here
//! ([`agent_nets`]) because they change who reaches the gateway.

/// A Compose network (data-model.md `Network`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Net {
    pub name: &'static str,
    /// `false` only for edge and egress networks.
    pub internal: bool,
    pub members: &'static [&'static str],
    /// Present only with `compose.stub.yaml` (development and CI).
    pub stub_only: bool,
}

const fn net(name: &'static str, internal: bool, members: &'static [&'static str]) -> Net {
    Net {
        name,
        internal,
        members,
        stub_only: false,
    }
}

/// Every network in the household stack, plus the stub-only `stub`.
pub const NETWORKS: &[Net] = &[
    // A database network per storing service: only it and Postgres.
    net("litellm-db", true, &["postgres", "litellm"]),
    net("openwebui-db", true, &["postgres", "open-webui"]),
    net("gateway-db", true, &["postgres", "gateway"]),
    net("infisical-db", true, &["postgres", "infisical"]),
    net("feeds-db", true, &["postgres", "miniflux"]),
    // Pair networks: one named link each.
    net("models", true, &["open-webui", "litellm"]),
    net("secrets", true, &["gateway", "infisical"]),
    net("notify", true, &["gateway", "ntfy"]),
    // Open WebUI to the gateway's chat listener (specs/010, ADR 0014).
    net("chat", true, &["open-webui", "gateway"]),
    // The gateway's model channel (specs/026, ADR 0033).
    net("gateway-model", true, &["gateway", "litellm"]),
    // Edge networks: one member each, for its published port and its
    // outbound access. Only the gateway is on one itself: every other
    // service's port is held by a forwarder (specs/054, ADR 0052; the
    // router's and ntfy's since specs/073, ADR 0071).
    net("webui-edge", false, &["webui-port"]),
    net("router-edge", false, &["router-port"]),
    net("gateway-edge", false, &["gateway"]),
    net("infisical-edge", false, &["infisical-port"]),
    net("ntfy-edge", false, &["ntfy-port"]),
    // A forwarder and the one service whose port it holds.
    net("webui-front", true, &["webui-port", "open-webui"]),
    net("infisical-front", true, &["infisical-port", "infisical"]),
    net("router-front", true, &["router-port", "litellm"]),
    net("ntfy-front", true, &["ntfy-port", "ntfy"]),
    // Resource networks (features 002, 006), unchanged.
    net("search", true, &["gateway", "searxng"]),
    // The converter, which reads every file (specs/106, ADR 0102): the
    // gateway's alone, with no way out.
    net("convert", true, &["gateway", "converter"]),
    net("feeds", true, &["gateway", "miniflux"]),
    // A service that fetches from the internet reaches it only through
    // its own proxy (specs/073, ADR 0071): the pair network to the proxy,
    // and the proxy's egress network, its one member's way out.
    net("ntfy-proxy", true, &["ntfy", "ntfy-out"]),
    net("ntfy-egress", false, &["ntfy-out"]),
    net("searxng-proxy", true, &["searxng", "searxng-out"]),
    net("searxng-egress", false, &["searxng-out"]),
    net("feeds-proxy", true, &["miniflux", "feeds-out"]),
    net("feeds-egress", false, &["feeds-out"]),
    // Each service's own Redis (feature 007), unchanged.
    net("openwebui-redis", true, &["redis-openwebui", "open-webui"]),
    net("infisical-redis", true, &["redis-infisical", "infisical"]),
    // Stub mode: the stub and the services that use its fakes.
    Net {
        name: "stub",
        internal: true,
        members: &["stub-llm", "litellm", "gateway"],
        stub_only: true,
    },
];

/// In stub mode the stub also joins `feeds-egress`, as the fake publisher.
pub const STUB_EXTRA: &[(&str, &str)] = &[("feeds-egress", "stub-llm")];

/// The ports each service listens on, on all of its networks.
pub const LISTENS: &[(&str, u16)] = &[
    ("postgres", 5432),
    ("litellm", 4000),
    ("open-webui", 8080),
    ("gateway", 7000),
    ("gateway", 7001),
    ("gateway", 7002),
    ("gateway", 7003),
    ("gateway", 7004),
    ("gateway", ADMIN_PORT),
    ("infisical", 8080),
    ("webui-port", 8080),
    ("infisical-port", 8080),
    ("router-port", 8080),
    ("ntfy-port", 8080),
    ("ntfy-out", PROXY_PORT),
    ("searxng-out", PROXY_PORT),
    ("feeds-out", PROXY_PORT),
    ("ntfy", 80),
    ("converter", 8000),
    ("miniflux", 8080),
    ("searxng", 8080),
    ("redis-openwebui", 6379),
    ("redis-infisical", 6379),
    ("stub-llm", 8000),
];

/// Services not started in stub mode (the stub stands in for them). None
/// since sesh's own embedding container was retired (specs/027).
pub const NOT_IN_STUB: &[&str] = &[];

/// Listeners bound only to loopback and their service's edge network
/// (the gateway's agent and approvals listeners; research.md R5), so no
/// other container reaches them.
pub const EDGE_ONLY: &[(&str, u16)] = &[
    ("gateway", 7000),
    ("gateway", 7002),
    ("gateway", 7003),
    ("gateway", 7004),
    ("gateway", ADMIN_PORT),
];

/// The gateway's admin listener (specs/017, ADR 0024): edge-only like the
/// approvals listener, and published on the host's loopback only.
pub const ADMIN_PORT: u16 = 7005;

/// The paths the stack uses (contracts/networks.md "Allowed paths").
/// Every other reachable pair is a `reverse` path: open because a network
/// carries traffic both ways, but unused.
pub const USED: &[(&str, &str, u16)] = &[
    ("litellm", "postgres", 5432),
    ("open-webui", "postgres", 5432),
    ("open-webui", "litellm", 4000),
    ("open-webui", "redis-openwebui", 6379),
    ("gateway", "postgres", 5432),
    ("gateway", "infisical", 8080),
    ("gateway", "ntfy", 80),
    ("gateway", "searxng", 8080),
    ("gateway", "converter", 8000),
    ("gateway", "miniflux", 8080),
    ("gateway", "litellm", 4000),
    // specs/022 (ADR 0029): the gateway posts results into people's chats,
    // over the `chat` network Open WebUI already uses to reach the relay.
    ("gateway", "open-webui", 8080),
    ("infisical", "postgres", 5432),
    ("infisical", "redis-infisical", 6379),
    // The forwarders (specs/054): each to the one service it fronts.
    ("webui-port", "open-webui", 8080),
    ("infisical-port", "infisical", 8080),
    ("router-port", "litellm", 4000),
    ("ntfy-port", "ntfy", 80),
    // The proxies (specs/073): each from the one service it serves.
    ("ntfy", "ntfy-out", PROXY_PORT),
    ("searxng", "searxng-out", PROXY_PORT),
    ("miniflux", "feeds-out", PROXY_PORT),
    ("miniflux", "postgres", 5432),
];

/// Used only in stub mode.
pub const USED_STUB: &[(&str, &str, u16)] = &[
    ("litellm", "stub-llm", 8000),
    ("gateway", "stub-llm", 8000),
    // The fake publisher, which Miniflux reaches through its proxy.
    ("feeds-out", "stub-llm", 8000),
];

/// The forwarders that hold the ports of services with no way out
/// (specs/054, ADR 0052; specs/073, ADR 0071): each forwarder, the
/// service it fronts and that service's port. Each listens on 8080.
pub const FORWARDERS: &[(&str, &str, u16)] = &[
    ("webui-port", "open-webui", 8080),
    ("infisical-port", "infisical", 8080),
    ("router-port", "litellm", 4000),
    ("ntfy-port", "ntfy", 80),
];

/// The proxies that are the only way out of the services that fetch from
/// the internet (specs/073, ADR 0071): each proxy and the one service it
/// serves. Each is the gateway's binary (`sesh-gateway proxy`).
pub const PROXIES: &[(&str, &str)] = &[
    ("ntfy-out", "ntfy"),
    ("searxng-out", "searxng"),
    ("feeds-out", "miniflux"),
];

/// The port each proxy listens on.
pub const PROXY_PORT: u16 = 3128;

/// The household's forwarder to its inference server (specs/073, ADR
/// 0071): the router's one way out, on the inference server's own port.
/// Per install ([`Install::router_out`]), and never in stub mode, whose
/// models are the stub's or the test-only inference stack's.
pub const ROUTER_OUT: &str = "router-out";
/// Its pair network with the router, and its egress network.
pub const ROUTER_OUT_NETWORK: &str = "router-out";
pub const ROUTER_EGRESS_NETWORK: &str = "router-egress";

/// Services that run only while a `sesh` command uses them, and are
/// stopped otherwise (specs/067): Infisical's loopback port.
pub const ON_DEMAND: &[&str] = &["infisical-port"];

/// The Compose profile the on-demand services are in, so no `up` that
/// doesn't name them starts them; `down` names it to remove them too.
pub const ON_DEMAND_PROFILE: &str = "secret-setup";

/// Services with no network but internal ones: no route to the internet,
/// the host or the household's network (specs/054; the router, ntfy,
/// SearXNG and Miniflux since specs/073, each through its forwarder or
/// proxy only).
pub const NO_WAY_OUT: &[&str] = &[
    "open-webui",
    "infisical",
    "litellm",
    "ntfy",
    "searxng",
    "miniflux",
];

/// The stack's services that run only when an agent's features reach
/// their component (specs/107, ADR 0103): each component, and the
/// services that run for it, its proxy included. `sesh-gateway features`
/// says what each feature reaches; the CLI starts the services for what
/// the agents' features reach, and stops the rest.
pub const OPTIONAL: &[(&str, &[&str])] = &[
    ("searxng", &["searxng", "searxng-out"]),
    ("miniflux", &["miniflux", "feeds-out"]),
    ("converter", &["converter"]),
];

/// The optional services for the components `reached`, in table order.
pub fn optional_services(reached: &[String]) -> Vec<&'static str> {
    OPTIONAL
        .iter()
        .filter(|(c, _)| reached.iter().any(|r| r == c))
        .flat_map(|(_, s)| s.iter().copied())
        .collect()
}

/// The optional services the components `reached` leave out.
pub fn left_out(reached: &[String]) -> Vec<&'static str> {
    let on = optional_services(reached);
    OPTIONAL
        .iter()
        .flat_map(|(_, s)| s.iter().copied())
        .filter(|s| !on.contains(s))
        .collect()
}

/// Every service, in a stable order.
pub fn services(stub: bool) -> Vec<&'static str> {
    let mut out: Vec<&'static str> = vec![];
    for n in NETWORKS.iter().filter(|n| stub || !n.stub_only) {
        for m in n.members {
            if !out.contains(m) && !(stub && NOT_IN_STUB.contains(m)) {
                out.push(m);
            }
        }
    }
    out
}

/// The networks a service is on, in table order.
pub fn networks_of(service: &str, stub: bool) -> Vec<&'static str> {
    let mut out: Vec<&'static str> = NETWORKS
        .iter()
        .filter(|n| (stub || !n.stub_only) && n.members.contains(&service))
        .map(|n| n.name)
        .collect();
    if stub {
        for (n, m) in STUB_EXTRA {
            if *m == service && !out.contains(n) {
                out.push(n);
            }
        }
    }
    out
}

fn members(net: &Net, stub: bool) -> Vec<&'static str> {
    let mut m = net.members.to_vec();
    if stub {
        m.extend(
            STUB_EXTRA
                .iter()
                .filter(|(n, _)| *n == net.name)
                .map(|(_, s)| *s),
        );
    }
    m
}

/// Whether `from` can open a connection to `to:port`: they share a
/// network and `to` listens on that port there.
pub fn reachable(from: &str, to: &str, port: u16, stub: bool) -> bool {
    reachable_with(from, to, port, stub, &Install::default())
}

/// The per-install parts of the layout: agents with a runtime (specs/009)
/// and agents with a browser (specs/010).
#[derive(Debug, Clone, Copy, Default)]
pub struct Install<'a> {
    pub runtimes: &'a [&'a str],
    pub browsers: &'a [&'a str],
    /// The test-only inference stack is in this stack (specs/025):
    /// stub mode with `SESH_INFERENCE_STACK` only, never a household's.
    pub inference_stack: bool,
    /// The port of [`ROUTER_OUT`], the router's way to the household's
    /// inference server (specs/073): outside stub mode only.
    pub router_out: Option<u16>,
}

/// [`ROUTER_OUT`]'s networks: a pair with the router, and its own way out.
pub fn router_out_nets() -> Vec<DynNet> {
    vec![
        DynNet {
            name: ROUTER_OUT_NETWORK.into(),
            internal: true,
            members: vec![ROUTER_OUT.into(), "litellm".into()],
        },
        DynNet {
            name: ROUTER_EGRESS_NETWORK.into(),
            internal: false,
            members: vec![ROUTER_OUT.into()],
        },
    ]
}

/// The test-only inference stack's service, its one network (shared
/// with the router only) and its ports (specs/025, ADR 0032).
pub const INFERENCE_SERVICE: &str = "inference";
pub const INFERENCE_NETWORK: &str = "inference";
pub const INFERENCE_PORTS: [u16; 3] = [8001, 8002, 8003];

pub fn inference_nets() -> Vec<DynNet> {
    vec![DynNet {
        name: INFERENCE_NETWORK.into(),
        internal: true,
        members: vec![INFERENCE_SERVICE.into(), "litellm".into()],
    }]
}

/// A network with owned names, for layouts that include agent runtimes.
#[derive(Debug, Clone, PartialEq)]
pub struct DynNet {
    pub name: String,
    pub internal: bool,
    pub members: Vec<String>,
}

/// The agent runtime's port (its ingress worker, specs/019).
pub const RUNTIME_PORT: u16 = 8642;
/// The browser's CDP port (specs/010).
pub const CDP_PORT: u16 = 9222;
/// The gateway's chat listener and browser egress proxy (specs/010).
pub const CHAT_PORT: u16 = 7003;
pub const EGRESS_PORT: u16 = 7004;

pub fn runtime_service(agent: &str) -> String {
    format!("runtime-{agent}")
}

pub fn browser_service(agent: &str) -> String {
    format!("browser-{agent}")
}

/// An agent runtime's pair networks (specs/009 research.md R6; since
/// specs/010 Open WebUI reaches the runtime only through the gateway, so
/// there is no `-chat` network).
pub fn agent_nets(agent: &str) -> Vec<DynNet> {
    let rt = runtime_service(agent);
    let pair = |name: String, other: &str| DynNet {
        name,
        internal: true,
        members: vec![rt.clone(), other.to_string()],
    };
    vec![
        pair(format!("agent-{agent}"), "gateway"),
        pair(format!("agent-{agent}-model"), "litellm"),
    ]
}

/// An agent browser's one network, shared only with the gateway
/// (specs/010 research.md R4).
pub fn browser_nets(agent: &str) -> Vec<DynNet> {
    vec![DynNet {
        name: browser_service(agent),
        internal: true,
        members: vec![browser_service(agent), "gateway".into()],
    }]
}

/// Every network, with the install's runtimes' and browsers' networks.
pub fn nets(stub: bool, i: &Install) -> Vec<DynNet> {
    let mut out: Vec<DynNet> = NETWORKS
        .iter()
        .filter(|n| stub || !n.stub_only)
        .map(|n| DynNet {
            name: n.name.into(),
            internal: n.internal,
            members: members(n, stub).into_iter().map(String::from).collect(),
        })
        .collect();
    for a in i.runtimes {
        out.extend(agent_nets(a));
    }
    for b in i.browsers {
        out.extend(browser_nets(b));
    }
    if i.inference_stack && stub {
        out.extend(inference_nets());
    }
    if i.router_out.is_some() && !stub {
        out.extend(router_out_nets());
    }
    out
}

pub fn services_with(stub: bool, i: &Install) -> Vec<String> {
    let mut out: Vec<String> = services(stub).into_iter().map(String::from).collect();
    out.extend(i.runtimes.iter().map(|a| runtime_service(a)));
    out.extend(i.browsers.iter().map(|a| browser_service(a)));
    if i.inference_stack && stub {
        out.push(INFERENCE_SERVICE.into());
    }
    if i.router_out.is_some() && !stub {
        out.push(ROUTER_OUT.into());
    }
    out
}

pub fn networks_of_with(service: &str, stub: bool, i: &Install) -> Vec<String> {
    let mut out: Vec<String> = networks_of(service, stub)
        .into_iter()
        .map(String::from)
        .collect();
    for n in nets(stub, i).into_iter().skip_while(|_| false) {
        let dynamic = !NETWORKS.iter().any(|s| s.name == n.name);
        if dynamic && n.members.iter().any(|m| m == service) {
            out.push(n.name);
        }
    }
    out
}

pub fn listens_with(i: &Install) -> Vec<(String, u16)> {
    let mut out: Vec<(String, u16)> = LISTENS.iter().map(|(s, p)| (s.to_string(), *p)).collect();
    out.extend(
        i.runtimes
            .iter()
            .map(|a| (runtime_service(a), RUNTIME_PORT)),
    );
    out.extend(i.browsers.iter().map(|a| (browser_service(a), CDP_PORT)));
    if i.inference_stack {
        out.extend(
            INFERENCE_PORTS
                .iter()
                .map(|p| (INFERENCE_SERVICE.to_string(), *p)),
        );
    }
    if let Some(p) = i.router_out {
        out.push((ROUTER_OUT.to_string(), p));
    }
    out
}

/// Whether `to` accepts `port` on `net`:
/// - the gateway's agent listener only on each runtime's `agent-<name>`
///   network (ADR 0012);
/// - its chat listener only on `chat`, when there are runtimes, and its
///   egress proxy only on each `browser-<name>` network (ADR 0013, 0014);
/// - its executor listener only on each `exec-<name>` network (#25);
/// - its approvals listener on no container network (ADR 0011).
fn bound_on(to: &str, port: u16, net: &str, i: &Install) -> bool {
    match (to, port) {
        ("gateway", 7000) => i.runtimes.iter().any(|a| net == format!("agent-{a}")),
        // The executor listener binds only on `exec-<agent>` (#25).
        ("gateway", 7001) => net.starts_with("exec-"),
        ("gateway", CHAT_PORT) => net == "chat" && !i.runtimes.is_empty(),
        ("gateway", EGRESS_PORT) => i.browsers.iter().any(|b| net == browser_service(b)),
        _ => !EDGE_ONLY.contains(&(to, port)),
    }
}

/// [`reachable`] with the install's runtimes and browsers.
pub fn reachable_with(from: &str, to: &str, port: u16, stub: bool, i: &Install) -> bool {
    if from == to || !listens_with(i).iter().any(|(s, p)| s == to && *p == port) {
        return false;
    }
    if stub && (NOT_IN_STUB.contains(&from) || NOT_IN_STUB.contains(&to)) {
        return false;
    }
    nets(stub, i).iter().any(|n| {
        n.members.iter().any(|m| m == from)
            && n.members.iter().any(|m| m == to)
            && bound_on(to, port, &n.name, i)
    })
}

/// The paths an agent runtime uses (data-model.md).
pub fn used_by_agent(agent: &str) -> Vec<(String, String, u16)> {
    let rt = runtime_service(agent);
    vec![
        (rt.clone(), "gateway".into(), 7000),
        (rt, "litellm".into(), 4000),
        ("open-webui".into(), "gateway".into(), CHAT_PORT),
        ("gateway".into(), runtime_service(agent), RUNTIME_PORT),
    ]
}

/// The paths an agent's browser uses (specs/010).
pub fn used_by_browser(agent: &str) -> Vec<(String, String, u16)> {
    vec![
        ("gateway".into(), browser_service(agent), CDP_PORT),
        (browser_service(agent), "gateway".into(), EGRESS_PORT),
    ]
}

/// [`matrix`] with the install's runtimes and browsers.
pub fn matrix_with(stub: bool, i: &Install) -> Vec<(String, String, u16, bool)> {
    let svcs = services_with(stub, i);
    let mut out = vec![];
    for from in &svcs {
        for (to, port) in listens_with(i) {
            if *from != to && svcs.contains(&to) {
                let ok = reachable_with(from, &to, port, stub, i);
                out.push((from.clone(), to, port, ok));
            }
        }
    }
    out
}

/// Every (from, to, port) the test probes, with the expected result.
pub fn matrix(stub: bool) -> Vec<(&'static str, &'static str, u16, bool)> {
    let svcs = services(stub);
    let mut out = vec![];
    for from in &svcs {
        for (to, port) in LISTENS {
            if from != to && svcs.contains(to) {
                out.push((*from, *to, *port, reachable(from, to, *port, stub)));
            }
        }
    }
    out
}

/// The database login rules' inputs (data-model.md `Database login
/// rule`): (role, database, network). The gateway has two logins on its
/// one network: its own and its sweeper's (specs/086).
pub const DB_LOGINS: &[(&str, &str, &str)] = &[
    ("litellm", "litellm", "litellm-db"),
    ("openwebui", "openwebui", "openwebui-db"),
    ("sesh_gateway", "gateway", "gateway-db"),
    ("sesh_sweeper", "gateway", "gateway-db"),
    ("infisical", "infisical", "infisical-db"),
    ("miniflux", "miniflux", "feeds-db"),
];

#[cfg(test)]
mod tests {
    use super::*;

    /// specs/107 T004: the services that follow features, and only those.
    #[test]
    fn optional_services_follow_what_is_reached() {
        let r = |c: &[&str]| c.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        assert_eq!(
            optional_services(&r(&["searxng"])),
            ["searxng", "searxng-out"]
        );
        assert_eq!(
            optional_services(&r(&["open-meteo", "converter", "miniflux"])),
            ["miniflux", "feeds-out", "converter"]
        );
        assert!(optional_services(&r(&[])).is_empty());
        assert_eq!(
            left_out(&r(&["miniflux"])),
            ["searxng", "searxng-out", "converter"]
        );
        // Each is a service of the stack, and none is the core's.
        let all = services(false);
        for (c, svcs) in OPTIONAL {
            assert!(svcs.contains(c), "{c} runs for itself");
            for s in *svcs {
                assert!(all.contains(s), "{s}");
                assert!(!["gateway", "postgres", "ntfy", "open-webui"].contains(s));
            }
        }
    }

    #[test]
    fn sesh_runs_no_embedding_service_of_its_own() {
        // specs/027 research.md R4: embedding is the inference layer's,
        // reached through the router on the model channel.
        for stub in [false, true] {
            assert!(!services(stub).contains(&"embed"));
        }
        assert!(NETWORKS.iter().all(|n| n.name != "embed"));
        assert!(reachable("gateway", "litellm", 4000, false));
    }

    #[test]
    fn there_is_no_catch_all_network() {
        assert!(NETWORKS.iter().all(|n| n.name != "default"));
    }

    #[test]
    fn edge_networks_have_one_member_and_no_service_has_two_ways_out() {
        for n in NETWORKS.iter().filter(|n| n.name.ends_with("-edge")) {
            assert!(!n.internal, "{}", n.name);
            assert_eq!(
                n.members.len(),
                1,
                "an edge network has one member: {}",
                n.name
            );
        }
        for stub in [false, true] {
            for s in services(stub) {
                let out: Vec<_> = networks_of(s, stub)
                    .into_iter()
                    .filter(|n| NETWORKS.iter().any(|x| x.name == *n && !x.internal))
                    .collect();
                assert!(
                    out.len() <= 1,
                    "{s} has more than one non-internal network: {out:?}"
                );
            }
        }
    }

    #[test]
    fn services_with_no_way_out_are_only_on_internal_networks() {
        // specs/054 FR-001, specs/073 US1: only internal networks, in every
        // mode; a forwarder holds each one's port, a proxy is its way out.
        let household = Install {
            router_out: Some(11434),
            ..Default::default()
        };
        for stub in [false, true] {
            let all = nets(stub, &household);
            for s in NO_WAY_OUT {
                for n in networks_of_with(s, stub, &household) {
                    let net = all.iter().find(|x| x.name == n).unwrap();
                    assert!(net.internal, "{s} is on {n}, which isn't internal");
                }
            }
        }
        let members = |n: &str| NETWORKS.iter().find(|x| x.name == n).unwrap().members;
        let sorted = |mut v: Vec<&'static str>| {
            v.sort();
            v
        };
        for (fwd, svc, port) in FORWARDERS {
            assert!(NO_WAY_OUT.contains(svc), "{svc}");
            let nets = networks_of(fwd, false);
            assert_eq!(nets.len(), 2, "{fwd}: its edge and its front: {nets:?}");
            let edge = nets.iter().find(|n| n.ends_with("-edge")).unwrap();
            let front = nets.iter().find(|n| n.ends_with("-front")).unwrap();
            assert_eq!(members(edge), &[*fwd], "{edge} holds only {fwd}");
            assert_eq!(
                sorted(members(front).to_vec()),
                sorted(vec![*fwd, *svc]),
                "{front} holds only {fwd} and {svc}"
            );
            // It reaches its own service and no other service.
            for (to, p) in LISTENS {
                if to != svc && to != fwd {
                    assert!(!reachable(fwd, to, *p, false), "{fwd} -> {to}:{p}");
                }
            }
            assert!(reachable(fwd, svc, *port, false), "{fwd} -> {svc}:{port}");
            assert!(LISTENS.contains(&(*fwd, 8080)), "{fwd} listens on 8080");
        }
        for (proxy, svc) in PROXIES {
            assert!(NO_WAY_OUT.contains(svc), "{svc}");
            let nets = networks_of(proxy, false);
            assert_eq!(nets.len(), 2, "{proxy}: its pair and its egress: {nets:?}");
            let egress = nets.iter().find(|n| n.ends_with("-egress")).unwrap();
            let pair = nets.iter().find(|n| n.ends_with("-proxy")).unwrap();
            assert!(
                !NETWORKS
                    .iter()
                    .find(|n| n.name == *egress)
                    .unwrap()
                    .internal
            );
            assert_eq!(members(egress), &[*proxy], "{egress} holds only {proxy}");
            assert_eq!(
                sorted(members(pair).to_vec()),
                sorted(vec![*proxy, *svc]),
                "{pair} holds only {proxy} and {svc}"
            );
            // Only its own service reaches it.
            for from in services(false) {
                assert_eq!(
                    reachable(from, proxy, PROXY_PORT, false),
                    from == *svc,
                    "{from} -> {proxy}"
                );
            }
        }
        // The services that have a way out of their own: the gateway, the
        // forwarders and the proxies (and, per install, the router's).
        for s in services(false) {
            let out = networks_of(s, false)
                .into_iter()
                .any(|n| !NETWORKS.iter().find(|x| x.name == n).unwrap().internal);
            let expected = s == "gateway"
                || FORWARDERS.iter().any(|(f, _, _)| *f == s)
                || PROXIES.iter().any(|(p, _)| *p == s);
            assert_eq!(out, expected, "{s}'s way out");
        }
    }

    #[test]
    fn the_router_reaches_the_inference_server_only_through_its_forwarder() {
        // specs/073 US1: a household's router has no way out but
        // `router-out`, on the inference server's port, and nothing else
        // reaches that forwarder.
        let i = Install {
            router_out: Some(11434),
            ..Default::default()
        };
        assert_eq!(
            networks_of_with(ROUTER_OUT, false, &i),
            vec![ROUTER_OUT_NETWORK, ROUTER_EGRESS_NETWORK]
        );
        assert!(reachable_with("litellm", ROUTER_OUT, 11434, false, &i));
        for from in services_with(false, &i) {
            assert_eq!(
                reachable_with(&from, ROUTER_OUT, 11434, false, &i),
                from == "litellm",
                "{from} -> {ROUTER_OUT}"
            );
        }
        for (to, port) in LISTENS {
            if *to != "litellm" {
                assert!(
                    !reachable_with(ROUTER_OUT, to, *port, false, &i),
                    "{ROUTER_OUT} -> {to}:{port}"
                );
            }
        }
        // Never in stub mode, nor without an inference server.
        assert!(!services_with(true, &i).contains(&ROUTER_OUT.to_string()));
        assert!(!services_with(false, &Install::default()).contains(&ROUTER_OUT.to_string()));
    }

    #[test]
    fn postgres_is_only_on_database_networks() {
        for n in networks_of("postgres", true) {
            assert!(n.ends_with("-db"), "postgres is on {n}");
        }
        let db: Vec<_> = DB_LOGINS.iter().map(|(_, _, n)| *n).collect();
        let mut on: Vec<_> = networks_of("postgres", false);
        on.sort();
        let mut want = db.clone();
        want.sort();
        want.dedup();
        assert_eq!(on, want, "one database network per service's logins");
    }

    #[test]
    fn every_used_path_is_reachable() {
        for (f, t, p) in USED {
            assert!(reachable(f, t, *p, false), "{f} -> {t}:{p}");
        }
        for (f, t, p) in USED_STUB {
            assert!(reachable(f, t, *p, true), "stub: {f} -> {t}:{p}");
            assert!(
                !reachable(f, t, *p, false),
                "{f} -> {t}:{p} only in stub mode"
            );
        }
    }

    #[test]
    fn the_lateral_paths_that_motivated_this_are_closed() {
        for (f, t, p) in [
            ("open-webui", "infisical", 8080),
            ("open-webui", "gateway", 7002),
            ("open-webui", "ntfy", 80),
            ("litellm", "gateway", 7000),
            ("litellm", "gateway", 7001),
            ("ntfy", "postgres", 5432),
            ("ntfy", "infisical", 8080),
            ("converter", "infisical", 8080),
            ("converter", "postgres", 5432),
            ("converter", "gateway", 7000),
            ("converter", "open-webui", 8080),
            ("miniflux", "gateway", 7002),
            ("open-webui", "redis-infisical", 6379),
        ] {
            assert!(!reachable(f, t, p, false), "{f} -> {t}:{p} must be closed");
        }
    }

    #[test]
    fn the_gateways_agent_and_approval_ports_reach_no_container() {
        for s in services(true) {
            for p in [7000, 7002, ADMIN_PORT] {
                assert!(!reachable(s, "gateway", p, true), "{s} -> gateway:{p}");
            }
        }
    }

    #[test]
    fn reverse_paths_are_the_shared_network_ones() {
        // A two-way network makes these reachable though unused; listing
        // them keeps a change visible.
        assert!(reachable("litellm", "open-webui", 8080, false));
        assert!(!reachable("infisical", "gateway", 7001, false), "#25");
        assert!(!USED.contains(&("litellm", "open-webui", 8080)));
    }

    const AGENTS: &[&str] = &["sam-agent", "ana-agent"];
    const I: Install = Install {
        runtimes: AGENTS,
        browsers: AGENTS,
        inference_stack: false,
        router_out: None,
    };

    #[test]
    fn agent_networks_are_internal_pairs_and_the_runtime_has_no_way_out() {
        for stub in [false, true] {
            let all = nets(stub, &I);
            for a in AGENTS {
                for svc in [runtime_service(a), browser_service(a)] {
                    let mine: Vec<_> = all.iter().filter(|n| n.members.contains(&svc)).collect();
                    assert!(!mine.is_empty(), "{svc}");
                    for n in mine {
                        assert!(
                            n.internal && n.members.len() == 2,
                            "{} is an internal pair",
                            n.name
                        );
                    }
                }
                assert_eq!(
                    networks_of_with(&runtime_service(a), stub, &I),
                    vec![format!("agent-{a}"), format!("agent-{a}-model")]
                );
                assert_eq!(
                    networks_of_with(&browser_service(a), stub, &I),
                    vec![browser_service(a)]
                );
            }
        }
    }

    #[test]
    fn a_runtime_reaches_its_destinations_and_nothing_else_that_matters() {
        let rt = runtime_service("sam-agent");
        for (f, t, p) in used_by_agent("sam-agent") {
            assert!(reachable_with(&f, &t, p, true, &I), "{f} -> {t}:{p}");
        }
        for (to, port) in [
            ("postgres", 5432),
            ("infisical", 8080),
            ("ntfy", 80),
            ("searxng", 8080),
            ("converter", 8000),
            ("miniflux", 8080),
            ("redis-openwebui", 6379),
            ("stub-llm", 8000),
            ("gateway", 7002),
            ("gateway", CHAT_PORT),
            ("gateway", EGRESS_PORT),
            ("open-webui", 8080),
        ] {
            assert!(
                !reachable_with(&rt, to, port, true, &I),
                "{rt} -> {to}:{port}"
            );
        }
        let other = runtime_service("ana-agent");
        assert!(!reachable_with(&rt, &other, RUNTIME_PORT, true, &I));
        assert!(
            !reachable_with(&rt, &browser_service("sam-agent"), CDP_PORT, true, &I),
            "only the gateway drives the browser"
        );
        assert!(
            !reachable_with("open-webui", &rt, RUNTIME_PORT, true, &I),
            "Open WebUI goes through the gateway"
        );
        // Reverse paths on the pairs: keyed, or refused by the peer check.
        // Not the executor port, which binds only on executor networks (#25).
        assert!(!reachable_with(&rt, "gateway", 7001, true, &I));
        assert!(reachable_with("litellm", &rt, RUNTIME_PORT, true, &I));
    }

    #[test]
    fn the_executor_port_is_on_no_shared_network() {
        // #25: `:7001` binds only on each `exec-<agent>` network (from the
        // generated overlay), so no service on a static network reaches it.
        for from in services(false) {
            assert!(
                !reachable(from, "gateway", 7001, false),
                "{from} -> gateway:7001"
            );
        }
        for from in services_with(true, &I) {
            assert!(
                !reachable_with(&from, "gateway", 7001, true, &I),
                "{from} -> gateway:7001"
            );
        }
    }

    #[test]
    fn a_browser_reaches_only_the_egress_proxy() {
        let br = browser_service("sam-agent");
        for (f, t, p) in used_by_browser("sam-agent") {
            assert!(reachable_with(&f, &t, p, true, &I), "{f} -> {t}:{p}");
        }
        for to in services_with(true, &I) {
            for (t, port) in listens_with(&I) {
                if t != to {
                    continue;
                }
                let ok = reachable_with(&br, &to, port, true, &I);
                // #25: not the executor port, which binds only on the
                // executor networks.
                let allowed = (to.as_str(), port) == ("gateway", EGRESS_PORT);
                assert_eq!(ok, allowed, "{br} -> {to}:{port}");
            }
        }
        assert!(!reachable_with(
            &br,
            &browser_service("ana-agent"),
            CDP_PORT,
            true,
            &I
        ));
    }

    #[test]
    fn the_gateways_listeners_reach_only_their_own_clients() {
        for s in services_with(true, &I) {
            assert_eq!(
                reachable_with(&s, "gateway", 7000, true, &I),
                s.starts_with("runtime-"),
                "{s} -> :7000"
            );
            assert_eq!(
                reachable_with(&s, "gateway", CHAT_PORT, true, &I),
                s == "open-webui",
                "{s} -> :7003"
            );
            assert_eq!(
                reachable_with(&s, "gateway", EGRESS_PORT, true, &I),
                s.starts_with("browser-"),
                "{s} -> :7004"
            );
            assert!(
                !reachable_with(&s, "gateway", 7002, true, &I),
                "{s} -> :7002"
            );
        }
        assert!(
            !reachable("open-webui", "gateway", CHAT_PORT, false),
            "no runtimes: no chat listener"
        );
        assert_eq!(
            matrix_with(true, &Install::default()).len(),
            matrix(true).len()
        );
    }

    #[test]
    fn db_logins_name_real_networks_shared_with_postgres() {
        for (role, db, net) in DB_LOGINS {
            let n = NETWORKS
                .iter()
                .find(|n| n.name == *net)
                .unwrap_or_else(|| panic!("{net}"));
            assert!(
                n.internal && n.members.contains(&"postgres") && n.members.len() == 2,
                "{role}/{db}"
            );
        }
    }

    #[test]
    fn the_inference_stack_is_in_the_layout_only_when_asked_and_only_in_stub_mode() {
        // specs/025 FR-011, FR-012.
        let none = Install::default();
        let with = Install {
            inference_stack: true,
            ..Default::default()
        };
        for stub in [false, true] {
            assert!(!services_with(stub, &none).contains(&INFERENCE_SERVICE.to_string()));
            assert!(
                !nets(stub, &none)
                    .iter()
                    .any(|n| n.name == INFERENCE_NETWORK)
            );
        }
        assert!(
            !services_with(false, &with).contains(&INFERENCE_SERVICE.to_string()),
            "never outside stub mode"
        );
        let n = nets(true, &with);
        let t = n.iter().find(|n| n.name == INFERENCE_NETWORK).unwrap();
        assert!(t.internal);
        assert_eq!(t.members, [INFERENCE_SERVICE, "litellm"]);
        // Only the router reaches it, and it reaches nothing that listens.
        assert!(reachable_with(
            "litellm",
            INFERENCE_SERVICE,
            8003,
            true,
            &with
        ));
        for from in ["gateway", "open-webui", "stub-llm", "postgres"] {
            assert!(
                !reachable_with(from, INFERENCE_SERVICE, 8001, true, &with),
                "{from}"
            );
        }
        for (to, port) in LISTENS {
            if *to != "litellm" {
                assert!(
                    !reachable_with(INFERENCE_SERVICE, to, *port, true, &with),
                    "{to}"
                );
            }
        }
    }
}
