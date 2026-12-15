//! `strict_stack` and `strict_ports_stack`: the stub stack with
//! `SESH_STUB_STRICT=1`, so with the household's own protections and none
//! of stub mode's relaxations. Each start checks that nothing of a test
//! stack is in effect; then `strict_stack` checks what the household's
//! isolation rests on, which only running containers prove: every
//! network path, every Postgres login and every Redis, and rotates their
//! secrets; and `strict_ports_stack` checks every port and the doctor's
//! checks of them, then runs the model eval once beside the stack,
//! through the household's router, which it leaves as it found it (the
//! eval's own proof is `eval_stack`'s).

use super::eval::{eval_json, eval_project_gone, reasons};
use super::*;

const STRICT: (&str, &str) = ("SESH_STUB_STRICT", "1");
const SAM: &AgentName = &AgentName("sam-agent");
const BEN: &AgentName = &AgentName("ben-agent");

/// (role, database, the service that uses it, its password's key).
const DB_ROLES: [(&str, &str, &str, &str); 7] = [
    ("litellm", "litellm", "litellm", "LITELLM_DB_PASSWORD"),
    (
        "openwebui",
        "openwebui",
        "open-webui",
        "OPENWEBUI_DB_PASSWORD",
    ),
    ("sesh_gateway", "gateway", "gateway", "GATEWAY_DB_PASSWORD"),
    ("sesh_sweeper", "gateway", "gateway", "SWEEPER_DB_PASSWORD"),
    (
        "infisical",
        "infisical",
        "infisical",
        "INFISICAL_DB_PASSWORD",
    ),
    (
        "paperless",
        "paperless",
        "paperless",
        "PAPERLESS_DB_PASSWORD",
    ),
    ("miniflux", "miniflux", "miniflux", "MINIFLUX_DB_PASSWORD"),
];

/// (client, its Redis, the network they alone share).
const REDIS_CLIENTS: [(&str, &str, &str); 3] = [
    ("open-webui", "redis-openwebui", "sesh_openwebui-redis"),
    ("infisical", "redis-infisical", "sesh_infisical-redis"),
    ("paperless", "redis-paperless", "sesh_paperless-redis"),
];

/// Objects in the current database that its owner doesn't own, other
/// than an extension's and array types (which follow their element type).
const NOT_OWNED_SQL: &str = "SELECT kind || ' ' || name || ' (' || pg_get_userbyid(owner) || ')' FROM ( \
  SELECT 'schema' AS kind, n.oid, n.nspname::text AS name, n.nspowner AS owner FROM pg_namespace n \
    WHERE n.nspname !~ '^pg_' AND n.nspname <> 'information_schema' \
      AND n.nspowner <> 'pg_database_owner'::regrole \
  UNION ALL SELECT 'relation', c.oid, c.oid::regclass::text, c.relowner FROM pg_class c \
    JOIN pg_namespace n ON n.oid = c.relnamespace \
    WHERE n.nspname !~ '^pg_' AND n.nspname <> 'information_schema' \
  UNION ALL SELECT 'routine', p.oid, p.oid::regprocedure::text, p.proowner FROM pg_proc p \
    JOIN pg_namespace n ON n.oid = p.pronamespace \
    WHERE n.nspname !~ '^pg_' AND n.nspname <> 'information_schema' \
  UNION ALL SELECT 'type', t.oid, t.oid::regtype::text, t.typowner FROM pg_type t \
    JOIN pg_namespace n ON n.oid = t.typnamespace \
    WHERE n.nspname !~ '^pg_' AND n.nspname <> 'information_schema' AND t.typcategory <> 'A' \
) o WHERE o.owner <> (SELECT datdba FROM pg_database WHERE datname = current_database()) \
  AND NOT EXISTS (SELECT FROM pg_depend d WHERE d.objid = o.oid AND d.deptype = 'e') \
ORDER BY 1 LIMIT 20";

/// The agent script plays the runtime's chats, and the eval's passing
/// side for the eval's tasks.
const ENV: [(&str, &str); 2] = [STRICT, ("STUB_SCRIPT", "agent")];

/// A strict stub stack, as both groups start it: sam with a runtime and
/// a browser, ben with a runtime; what sesh printed.
fn strict(s: &Stack) -> Vec<String> {
    s.step(
        "setup",
        "a strict stub stack: sam with a runtime and a browser, ben with a runtime",
    );
    let mut printed = vec![s.init(&["--stub", "--admin-email", "admin@sesh.test"])];
    s.user("sam");
    s.user("ben");
    s.step(
        "L-EGR-031",
        "a strict stack offers no test-only feature to `sesh agent add`",
    );
    let refused = s.sesh_env(
        &[STRICT],
        &[
            "agent",
            "add",
            "--name",
            "tester",
            "--features",
            "testgate",
            "--owner",
            "sam",
        ],
    );
    assert!(
        !refused.status.success(),
        "L-EGR-031: a strict stack accepted testgate"
    );
    s.agent_env(&[STRICT], SAM, "sam", "web,news,docs,browser,memory", true);
    s.agent_env(&[STRICT], BEN, "ben", "web,docs", true);
    // sam's agent is granted scripts and ben's isn't (specs/038): only
    // sam's has an executor, its network and the `execute` tool.
    s.sesh_env_ok(&[STRICT], &["agent", "set", SAM, "--scripts", "on"]);
    // Granted by hand anyway: the gateway still serves no test feature.
    let gateway_dir = s.dir.join("gateway");
    let mut agents = sesh_core::AgentsFile::load(&gateway_dir).unwrap();
    let sam = agents.agents.iter_mut().find(|a| a.id == SAM.id()).unwrap();
    if !sam.features.iter().any(|f| f == "testgate") {
        sam.features.push("testgate".into());
        agents.save(&gateway_dir).unwrap();
    }
    printed.push(s.up(&ENV));
    // sam chats with sam's agent: a household's gateway starts a run for
    // nothing else.
    s.people(&["sam"], &ENV);
    no_relaxation_is_in_effect(s);
    printed
}

/// What the household's isolation rests on: no relaxation, every network
/// path, every Postgres login and Redis, and the rotations of their
/// secrets.
#[test]
#[ignore = "needs Docker and the dev images; run with `make stack-test`"]
pub(crate) fn strict_stack() {
    let s = Stack::new("strict-stack");
    let printed = strict(&s);
    the_browser_and_news_keep_to_public_addresses(&s);
    every_network_path_is_the_layouts(&s);
    every_database_login_is_its_services(&s);
    every_redis_is_its_clients(&s, &ENV);
    rotations(&s, &ENV);
    s.step("L-SEC-032", "nothing sesh printed holds a secret value");
    assert_printed_no_secret(&s, &printed);
}

/// Every port on loopback and the doctor's checks of them, then the model
/// eval once beside the stack, through the household's router.
#[test]
#[ignore = "needs Docker and the dev images; run with `make stack-test`"]
pub(crate) fn strict_ports_stack() {
    let s = Stack::new("strict-ports-stack");
    let mut printed = strict(&s);
    ports_are_on_loopback(&s);
    printed.extend(the_eval_beside_the_stack(&s));
    s.step("L-SEC-032", "nothing sesh printed holds a secret value");
    assert_printed_no_secret(&s, &printed);
}

fn no_relaxation_is_in_effect(s: &Stack) {
    s.step(
        "L-EGR-031",
        "with SESH_STUB_STRICT=1 the stack runs without any of TEST_RELAXATIONS",
    );
    let compose = s.dir.join("compose");
    assert!(
        !compose.join("compose.relax.yaml").exists(),
        "L-EGR-031: a strict stack wrote the relaxations"
    );
    assert!(
        !compose.join("compose.inference.yaml").exists(),
        "L-EGR-031: a strict stack wrote the inference stack's overlay"
    );
    let running =
        String::from_utf8_lossy(&s.compose(&[], &[], &["ps", "--services"]).stdout).into_owned();
    assert!(
        !running.lines().any(|l| l.trim() == "inference"),
        "L-EGR-031: the inference stack runs: {running}"
    );
    let feeds_out = s.inspect("feeds-out", "{{json .Config.Cmd}}");
    assert!(
        !feeds_out.contains("stub-llm"),
        "L-EGR-031: Miniflux's proxy opens the fake publisher: {feeds_out}"
    );
    let env = s.inspect("gateway", "{{range .Config.Env}}{{println .}}{{end}}");
    assert!(
        !env.lines().any(|l| l == "SESH_GATEWAY_TEST_FEATURES=1"),
        "L-EGR-031: gateway has SESH_GATEWAY_TEST_FEATURES=1"
    );
    let settings: toml::Value =
        toml::from_str(&std::fs::read_to_string(s.dir.join("gateway/gateway.toml")).unwrap())
            .unwrap();
    let text = settings.to_string();
    for relaxed in [
        "http_login",
        "private_feeds",
        "fake-news.test",
        "fake-bank.test",
    ] {
        assert!(
            !text.contains(relaxed),
            "L-EGR-031: the gateway's settings carry {relaxed}"
        );
    }
    assert_ne!(
        settings["approval_wait_secs"].as_integer(),
        Some(5),
        "L-EGR-031: the test's short wait"
    );

    s.step(
        "L-EGR-031, L-ISO-090",
        "a household's gateway serves no test-only feature, even granted by hand, and no test route",
    );
    let mut sam = s.mcp(SAM);
    let listed = sam.tools();
    assert!(
        !listed.iter().any(|t| t.starts_with("testgate")),
        "L-EGR-031: testgate is listed: {listed:?}"
    );
    let called = sam.tool("testgate_act", json!({"note": "x"}));
    assert!(
        !called.contains("\"result\""),
        "L-EGR-031: testgate answers: {called}"
    );
    let (st, commands) = s.admin_call("GET", "/admin/commands", None);
    assert_eq!(st, 200, "{commands}");
    assert!(
        !commands.to_string().contains("testcred"),
        "L-EGR-031: a test-only feature's commands: {commands}"
    );
    // An agent's call outside a chat's run does nothing.
    let out = sam.tool("web_search", json!({"query": "varden"}));
    assert!(out.contains("no run in progress"), "{out}");
    let out = sam.execute("async () => await web.search({ query: \"varden\" })");
    assert!(out.contains("no run in progress"), "{out}");

    s.step(
        "specs/038 FR-008, FR-010, FR-011",
        "scripts are a grant: only the granted agent is offered `execute` and has an executor; another's script is refused and audited",
    );
    assert!(sam.tools().contains(&"execute".to_string()));
    let mut ben = s.mcp(BEN);
    let bens = ben.tools();
    assert!(
        !bens.contains(&"execute".to_string()) && bens.contains(&"web_search".to_string()),
        "ben's tools: {bens:?}"
    );
    let refused = ben.execute("async () => 1 + 1");
    assert!(
        refused.contains("scripts are not enabled"),
        "an ungranted script: {refused}"
    );
    assert_eq!(
        s.audit_count(&format!(
            "agent = '{BEN}' AND outcome = 'refused' AND reason = 'a script from an agent without scripts'"
        )),
        1,
        "the refusal is audited"
    );
    assert!(
        s.container(&format!("executor-{BEN}")).is_empty(),
        "an ungranted agent has an executor"
    );
    assert!(
        !s.network_exists(&format!("exec-{BEN}")),
        "an ungranted agent has an executor network"
    );
    for path in [
        "/admin/test/chat",
        "/admin/test/chat/end",
        "/admin/test/asks",
        "/admin/test/answer",
    ] {
        let (st, body) = s.admin_call(
            "POST",
            path,
            Some(json!({"agent": SAM, "message": "hello", "run": 1})),
        );
        assert_eq!(
            st, 404,
            "L-ISO-090: {path} on a household's gateway: {body}"
        );
    }
    assert_eq!(
        s.audit_count("reason = 'a test stack''s chat started'"),
        0,
        "L-ISO-090: a test chat was started"
    );
}

fn the_browser_and_news_keep_to_public_addresses(s: &Stack) {
    s.step(
        "L-EGR-031",
        "without the relaxations the browser refuses the fake site's private address and the gateway refuses a private feed",
    );
    let opened = || {
        s.audit_count(&format!(
            "agent = '{SAM}' AND feature = 'browser' AND action = 'open' AND outcome = 'allowed'"
        ))
    };
    // A site new to a chat asks first (specs/055); sam's rule lets the
    // open run, so it meets the egress refusal.
    s.sesh_ok(&[
        "rules",
        "allow",
        "sam",
        "--action",
        "browser.open",
        "--site",
        "fake-news.test",
    ]);
    let before = opened();
    let a = relay_text(s, "[agent:browse] open the article");
    assert!(
        a.contains("didn't work"),
        "L-EGR-031: the browser opened a private address: {a}"
    );
    assert_eq!(opened(), before, "L-EGR-031: a private address was opened");
    let out = s.sesh_env(
        &[STRICT],
        &[
            "news",
            "add",
            "sam",
            "--url",
            &format!("{FAKE_NEWS}/ferry.xml"),
            "--name",
            "ferry",
        ],
    );
    assert!(!out.status.success(), "L-EGR-031: a private feed was added");
    let why = String::from_utf8_lossy(&out.stderr);
    assert!(
        why.contains("home network"),
        "L-EGR-031: the gateway's own refusal: {why}"
    );

    s.step(
        "L-SEC-012",
        "no stored login is filled on a site the browser can't properly reach",
    );
    let out = s.sesh_ok(&["browser", "add_login", "sam", "--site", "fake-bank.test"]);
    let link = out
        .lines()
        .find(|l| l.contains("/p/core/login/"))
        .unwrap_or_else(|| panic!("no card address: {out}"))
        .trim();
    let (st, v) = Card::from_link(link).act(
        "save",
        json!({"username": "ana@example.org", "password": "hunter2-strict"}),
    );
    assert_eq!(st, 200, "the login is stored: {v}");
    let a = relay_text(s, "[agent:login] my statement");
    assert!(!a.contains("Login: done"), "L-SEC-012: {a}");
    assert!(
        !s.sites_seen().iter().any(|x| x["kind"] == "login"),
        "L-SEC-012: a login was filled on a strict stack"
    );
}

/// The install the stack test made, for the layout's per-install parts.
fn install() -> layout::Install<'static> {
    let ids: &'static [&'static str] = Box::leak(Box::new([SAM.id(), BEN.id()]));
    layout::Install {
        runtimes: ids,
        browsers: &ids[..1],
        inference_stack: false,
        // Stub mode: the router reaches the stub directly (specs/073).
        router_out: None,
    }
}

fn every_network_path_is_the_layouts(s: &Stack) {
    s.step(
        "L-EGR-003, L-EGR-005, L-EGR-013, L-EGR-017, L-EGR-026, L-EGR-054",
        "every running container is on exactly the networks the layout lists, each internal or not as listed, and none is on a catch-all",
    );
    let i = install();
    // Only sam's agent is granted scripts.
    let executors: Vec<String> = [SAM].iter().map(|a| format!("executor-{a}")).collect();

    s.step(
        "L-EGR-012",
        "after `sesh up`, the secret store's loopback port is closed: its forwarder is stopped and the port refuses (specs/067)",
    );
    for on_demand in layout::ON_DEMAND {
        assert!(
            s.container(on_demand).is_empty(),
            "specs/067: {on_demand} still runs after `sesh up`"
        );
    }
    let infisical_port: std::net::SocketAddr = "127.0.0.1:8222".parse().unwrap();
    assert!(
        std::net::TcpStream::connect_timeout(&infisical_port, Duration::from_secs(2)).is_err(),
        "specs/067: the secret store's loopback port accepted a connection"
    );

    s.step(
        "L-EGR-012",
        "from every container, the host's published ports through host.docker.internal: none from a service with no edge network, and never the secret store's (specs/067)",
    );
    let has_edge = |svc: &str| {
        layout::networks_of_with(svc, true, &i).iter().any(|n| {
            layout::nets(true, &i)
                .iter()
                .any(|x| &x.name == n && !x.internal)
        })
    };
    let published = [3000u16, 4000, 7000, 7002, 7005, 8090, 8222];
    let mut host_wrong = vec![];
    let mut host_reached = vec![];
    let running: Vec<String> = layout::services_with(true, &i)
        .into_iter()
        .filter(|x| !layout::ON_DEMAND.contains(&x.as_str()))
        .chain(executors.iter().cloned())
        .collect();
    for from in &running {
        let targets: Vec<(String, u16)> = published
            .iter()
            .map(|p| ("host.docker.internal".to_string(), *p))
            .collect();
        for ((_, port), ok) in targets.iter().zip(s.probe_many(from, &targets)) {
            if !ok {
                continue;
            }
            if *port == 8222 || !has_edge(from) {
                host_wrong.push(format!("{from} -> host:{port}"));
            } else {
                host_reached.push(format!("{from} -> host:{port}"));
            }
        }
    }
    if !host_reached.is_empty() {
        // Docker Desktop forwards host.docker.internal to the Mac's
        // loopback: these ports rely on their tokens (threat model F11).
        eprintln!(
            "   reached through host.docker.internal: {}",
            host_reached.join(", ")
        );
    }
    assert!(
        host_wrong.is_empty(),
        "specs/067: reached the host's published ports:\n{}",
        host_wrong.join("\n")
    );

    // Its forwarder runs for the layout checks below, then stops again.
    for on_demand in layout::ON_DEMAND {
        let out = s.compose(&[], &[], &["up", "-d", "--wait", on_demand]);
        assert!(out.status.success(), "start {on_demand}: {out:?}");
    }

    for svc in layout::services_with(true, &i) {
        let mut want: Vec<String> = layout::networks_of_with(&svc, true, &i)
            .iter()
            .map(|n| format!("sesh_{n}"))
            .collect();
        if svc == "gateway" {
            want.extend(executors.iter().map(|e| format!("sesh_exec-{}", &e[9..])));
        }
        want.sort();
        assert_eq!(s.network_names(&svc), want, "L-EGR-003: {svc}'s networks");
        assert_eq!(
            s.inspect(
                &svc,
                "{{range $p, $b := .NetworkSettings.Ports}}{{if $b}}{{$p}} {{end}}{{end}}"
            )
            .split_whitespace()
            .filter(|p| !published_on_loopback(s, &svc, p))
            .count(),
            0,
            "L-EGR-012: {svc} publishes a port beyond loopback"
        );
    }
    for (e, a) in executors.iter().zip([SAM]) {
        assert_eq!(
            s.network_names(e),
            vec![format!("sesh_exec-{a}")],
            "L-EGR-010: {e}'s networks"
        );
    }
    assert!(
        !s.network_exists("default"),
        "L-EGR-003: sesh_default exists"
    );
    for n in layout::nets(true, &i) {
        let internal = String::from_utf8_lossy(
            &Command::new("docker")
                .args([
                    "network",
                    "inspect",
                    "-f",
                    "{{.Internal}}",
                    &format!("sesh_{}", n.name),
                ])
                .output()
                .unwrap()
                .stdout,
        )
        .trim()
        .to_string();
        assert_eq!(
            internal,
            n.internal.to_string(),
            "L-EGR-003, L-EGR-034: whether {} is internal",
            n.name
        );
    }
    let (st, detail) = s.check("network-layout");
    assert_eq!(st, "pass", "L-OPS-045: {detail}");

    s.step(
        "L-EGR-007, L-EGR-001, L-EGR-008, L-EGR-009, L-EGR-010, L-EGR-013, L-EGR-017, L-EGR-024, L-EGR-026, L-ISO-047, L-CRD-031, L-OPS-002",
        "between every pair of services and on every listening port, a connection opens if and only if the layout says so",
    );
    let mut sources = layout::services_with(true, &i);
    sources.extend(executors.iter().cloned());
    let addrs: std::collections::BTreeMap<String, Vec<String>> = sources
        .iter()
        .map(|x| (x.clone(), s.addresses_of(x)))
        .collect();
    let mut listens = layout::listens_with(&i);
    // The admin port: on no container network at all.
    listens.push(("gateway".into(), layout::ADMIN_PORT));
    let mut wrong = vec![];
    for from in &sources {
        let mut targets = vec![("1.1.1.1".to_string(), 443)];
        let mut expect = vec![("the internet".to_string(), 443, None)];
        for (to, port) in &listens {
            if to == from || !addrs.contains_key(to) {
                continue;
            }
            let want = if executors.contains(from) {
                to == "gateway" && *port == 7001
            } else {
                *port != layout::ADMIN_PORT && layout::reachable_with(from, to, *port, true, &i)
            };
            for a in &addrs[to] {
                targets.push((a.clone(), *port));
                expect.push((to.clone(), *port, Some(want)));
            }
        }
        let got = s.probe_many(from, &targets);
        let mut seen: std::collections::BTreeMap<(String, u16), (Option<bool>, bool)> =
            Default::default();
        for ((to, port, want), ok) in expect.into_iter().zip(got) {
            seen.entry((to, port)).or_insert((want, false)).1 |= ok;
        }
        for ((to, port), (want, ok)) in seen {
            match want {
                Some(w) if w != ok => wrong.push(format!(
                    "{from} -> {to}:{port}: expected {}, got {}",
                    if w { "open" } else { "closed" },
                    if ok { "open" } else { "closed" }
                )),
                // L-EGR-034: only a service on an edge network reaches out.
                None if ok
                    && !layout::networks_of_with(from, true, &i).iter().any(|n| {
                        layout::nets(true, &i)
                            .iter()
                            .any(|x| &x.name == n && !x.internal)
                    }) =>
                {
                    wrong.push(format!("{from} reached the internet"))
                }
                _ => {}
            }
        }
    }
    assert!(
        wrong.is_empty(),
        "L-EGR-007: reachability differs from the layout:\n{}",
        wrong.join("\n")
    );

    s.step(
        "L-EGR-034",
        "a container with no edge network resolves no outside name (threat model F26, specs/082 FR-007)",
    );
    let mut resolved = vec![];
    for from in &sources {
        let edge = layout::networks_of_with(from, true, &i).iter().any(|n| {
            layout::nets(true, &i)
                .iter()
                .any(|x| &x.name == n && !x.internal)
        });
        if edge {
            continue;
        }
        match s.resolves_from(from, "example.com") {
            Some(false) => {}
            Some(true) => resolved.push(format!("{from} resolved example.com")),
            None => resolved.push(format!("{from}: the lookup couldn't resolve localhost")),
        }
    }
    assert!(
        resolved.is_empty(),
        "L-EGR-034: an internal-only container resolves outside names:\n{}",
        resolved.join("\n")
    );

    s.step(
        "L-EGR-035",
        "with CI's internet block on, a proxy on an egress network reaches no internet",
    );
    if std::env::var("SESH_TEST_NO_INTERNET").as_deref() == Ok("1") {
        assert!(
            !s.probe_from("searxng-out", "1.1.1.1:443"),
            "L-EGR-035: searxng-out reached the internet under CI's block"
        );
    } else {
        eprintln!("   (SESH_TEST_NO_INTERNET isn't set: CI's block isn't on here)");
    }

    s.step(
        "L-EGR-035",
        "SearXNG's way out opens only its engines' domains: another public host is refused before any lookup (specs/083, #198)",
    );
    let refused = "not a place this service goes";
    let other = through_proxy(s, "searxng", "searxng-out:3128", "example.com:443");
    assert!(
        other.starts_with("HTTP/1.1 403") && other.contains(refused),
        "#198: searxng-out opened a host no engine names: {other:?}"
    );
    let engine = through_proxy(s, "searxng", "searxng-out:3128", "search.brave.com:443");
    assert!(
        !engine.contains(refused),
        "#198: searxng-out refused a default engine's host: {engine:?}"
    );

    s.step(
        "L-EGR-034",
        "Open WebUI reaches the router only through its gate, which refuses a picture named by its address (specs/085, #199)",
    );
    assert!(
        !s.probe_from("open-webui", "litellm:4000"),
        "#199: Open WebUI reaches the router around its gate"
    );
    let body = r#"{"model":"agent-main","messages":[{"role":"user","content":[{"type":"image_url","image_url":{"url":"https://example.com/x.png"}}]}]}"#;
    let script = format!(
        "exec 3<>/dev/tcp/router-gate/8080 || exit 1\n\
         printf 'POST /v1/chat/completions HTTP/1.1\\r\\nHost: router-gate\\r\\nContent-Type: application/json\\r\\nContent-Length: {}\\r\\nConnection: close\\r\\n\\r\\n%s' '{body}' >&3\n\
         timeout 20 head -c 512 <&3\n",
        body.len()
    );
    let (_, answer) = s.bash_in("open-webui", &script);
    assert!(
        answer.starts_with("HTTP/1.1 400") && answer.contains("not by its address"),
        "#199: the gate passed a picture by its address: {answer:?}"
    );

    s.step(
        "L-OPS-045",
        "`sesh doctor`'s network-layout fails naming the service and the network when a container is on an extra network, and passes when put right",
    );
    let id = s.container("ntfy");
    let connect = |verb: &str| {
        Command::new("docker")
            .args(["network", verb, "sesh_gateway-db", &id])
            .output()
            .unwrap()
            .status
            .success()
    };
    assert!(connect("connect"));
    let (st, detail) = s.check("network-layout");
    assert_eq!(st, "fail", "L-OPS-045: an extra network passed: {detail}");
    assert!(
        detail.contains("ntfy") && detail.contains("gateway-db"),
        "L-OPS-045: {detail}"
    );
    assert!(connect("disconnect"));
    let (st, detail) = s.check("network-layout");
    assert_eq!(st, "pass", "L-OPS-045: {detail}");

    for on_demand in layout::ON_DEMAND {
        let out = s.compose(&[], &[], &["stop", on_demand]);
        assert!(out.status.success(), "stop {on_demand}: {out:?}");
    }
    let (st, detail) = s.check("secret-store-port");
    assert_eq!(st, "pass", "specs/067: {detail}");
}

/// The first line and body of the proxy at `proxy`'s answer to a CONNECT
/// for `target`, asked from `service`'s network namespace with bash from
/// the gateway image.
fn through_proxy(s: &Stack, service: &str, proxy: &str, target: &str) -> String {
    let id = s.container(service);
    assert!(!id.is_empty(), "{service} isn't running");
    let (host, port) = proxy.rsplit_once(':').unwrap();
    let script = format!(
        "exec 3<>/dev/tcp/{host}/{port} || exit 1\n\
         printf 'CONNECT {target} HTTP/1.1\\r\\nHost: {target}\\r\\n\\r\\n' >&3\n\
         timeout 20 head -c 512 <&3\n"
    );
    let out = Command::new("docker")
        .args([
            "run",
            "--rm",
            "--network",
            &format!("container:{id}"),
            "--entrypoint",
            "bash",
            "sesh-gateway:dev",
            "-c",
            &script,
        ])
        .output()
        .expect("docker run");
    String::from_utf8_lossy(&out.stdout).into_owned()
}

/// Whether `service`'s published `port` (as `8080/tcp`) binds loopback only.
fn published_on_loopback(s: &Stack, service: &str, port: &str) -> bool {
    let b = s.inspect(
        service,
        &format!("{{{{json (index .NetworkSettings.Ports \"{port}\")}}}}"),
    );
    let v: Value = serde_json::from_str(&b).unwrap_or(Value::Null);
    v.as_array().is_some_and(|a| {
        a.iter()
            .all(|x| x["HostIp"].as_str().is_some_and(|h| h.starts_with("127.")))
    })
}

fn every_database_login_is_its_services(s: &Stack) {
    s.step(
        "L-ISO-081",
        "each service's login opens only its own database, has no administrative right, and owns its database and all in it",
    );
    let others = ["gateway", "sesh", "postgres"];
    for (role, db, _, _) in DB_ROLES {
        let (ok, out) = s.psql_as(role, db, "SELECT 1");
        assert!(ok, "L-ISO-081: {role} can't open its own database: {out}");
        for other in DB_ROLES
            .iter()
            .map(|r| r.1)
            .chain(others)
            .filter(|d| *d != db)
        {
            assert!(
                !s.psql_as(role, other, "SELECT 1").0,
                "L-ISO-081: the {role} login opened {other}"
            );
        }
        assert_eq!(
            s.sql_in(
                "sesh",
                &format!(
                    "SELECT rolsuper OR rolcreatedb OR rolcreaterole OR rolreplication OR rolbypassrls FROM pg_roles WHERE rolname = '{role}'"
                )
            ),
            "f",
            "L-ISO-081: {role} has an administrative right"
        );
        if db != "gateway" {
            assert_eq!(
                s.sql_in(db, "SELECT pg_get_userbyid(datdba) FROM pg_database WHERE datname = current_database()"),
                role,
                "L-ISO-081: the {db} database's owner"
            );
            let left = s.sql_in(db, NOT_OWNED_SQL);
            assert!(left.is_empty(), "L-ISO-081: in {db}, not {role}'s: {left}");
        }
    }
    // specs/086: every owner's rows are the sweeper's login's alone. The
    // gateway's own login can't become it, and no policy turns on for a
    // setting any statement could set.
    assert_eq!(
        s.sql_in(
            "sesh",
            "SELECT pg_has_role('sesh_gateway', 'sesh_sweeper', 'MEMBER')"
        ),
        "f",
        "L-ISO-081: the gateway's login can become the sweeper"
    );
    let policies = s.sql(
        "SELECT string_agg(tablename || ': ' || coalesce(qual, ''), E'\\n') FROM pg_policies WHERE policyname = 'sesh_owner'",
    );
    assert!(!policies.is_empty(), "L-ISO-081: no owner policy");
    for p in policies.lines() {
        assert!(
            p.contains("'sesh_sweeper'") && !p.contains("all_owners"),
            "L-ISO-081: an owner policy that isn't the sweeper's alone: {p}"
        );
    }
    let public = s.sql_in(
        "sesh",
        "SELECT string_agg(datname, ',') FROM pg_database WHERE has_database_privilege('public', datname, 'CONNECT') AND NOT datistemplate",
    );
    assert!(
        public.is_empty() || public == "postgres",
        "L-ISO-081: CONNECT is PUBLIC's on {public}"
    );

    s.step(
        "L-OPS-041",
        "an extension that needs the superuser was made by the migration, not by a service",
    );
    let ext = s.sql("SELECT string_agg(extname || ':' || pg_get_userbyid(extowner), ',') FROM pg_extension WHERE extname <> 'plpgsql'");
    assert!(
        ext.contains("vector:sesh"),
        "L-OPS-041: the gateway's extensions: {ext}"
    );

    s.step(
        "L-ISO-082, L-ISO-084",
        "each login is accepted only from its own database network, the superuser never over the network, and the rules are the networks' real ranges",
    );
    let pg_pw = s.secret("POSTGRES_PASSWORD");
    for (role, db, svc, key) in DB_ROLES {
        let pw = s.secret(key);
        let (ok, err) = s.psql_from(svc, role, db, &pw);
        assert!(ok, "L-ISO-084: {role} can't log in from {svc}: {err}");
        for (_, _, other, _) in DB_ROLES.iter().filter(|r| r.2 != svc) {
            let (ok, err) = s.psql_from(other, role, db, &pw);
            assert!(
                !ok && err.contains("pg_hba.conf"),
                "L-ISO-084: {role} from {other}: {err}"
            );
        }
        let (ok, err) = s.psql_from(svc, "sesh", "sesh", &pg_pw);
        assert!(
            !ok && err.contains("pg_hba.conf"),
            "L-ISO-082: the superuser logged in from {svc}: {err}"
        );
        let env = s.inspect(svc, "{{range .Config.Env}}{{println .}}{{end}}");
        assert!(
            !env.contains("://sesh:") && !env.contains(&pg_pw),
            "L-ISO-082: {svc} is given the superuser"
        );
    }
    let rules = s.sql("SELECT coalesce(database[1], '') || ' ' || coalesce(user_name[1], '') || ' ' || coalesce(address, '') || '/' || coalesce(netmask, '') FROM pg_hba_file_rules WHERE type = 'host' AND auth_method = 'scram-sha-256' ORDER BY 1");
    for line in rules.lines() {
        assert!(
            DB_ROLES
                .iter()
                .any(|(role, db, _, _)| line.starts_with(&format!("{db} {role} "))),
            "L-ISO-084: a network rule for no service login: {line}"
        );
    }
    for (role, db, _, _) in DB_ROLES {
        let net = layout::DB_LOGINS
            .iter()
            .find(|(r, _, _)| *r == role)
            .unwrap()
            .2;
        let subnet = String::from_utf8_lossy(
            &Command::new("docker")
                .args([
                    "network",
                    "inspect",
                    "-f",
                    "{{range .IPAM.Config}}{{.Subnet}} {{end}}",
                    &format!("sesh_{net}"),
                ])
                .output()
                .unwrap()
                .stdout,
        )
        .trim()
        .to_string();
        let prefix = subnet.split('/').next().unwrap();
        assert!(
            rules
                .lines()
                .any(|l| l.starts_with(&format!("{db} {role} {prefix}/"))),
            "L-ISO-084: no rule for {role} on {subnet}: {rules}"
        );
    }
    let last = s.sql("SELECT type || ' ' || auth_method FROM pg_hba_file_rules ORDER BY line_number DESC LIMIT 1");
    assert_eq!(
        last, "host reject",
        "L-ISO-084: the last rule rejects everything else"
    );

    s.step(
        "L-OPS-044",
        "`sesh doctor`'s db-isolation passes, and fails naming a database the superuser owns",
    );
    let (st, detail) = s.check("db-isolation");
    assert_eq!(st, "pass", "L-OPS-044: {detail}");
    s.sql_in("sesh", "ALTER DATABASE miniflux OWNER TO sesh");
    let (st, detail) = s.check("db-isolation");
    s.sql_in("sesh", "ALTER DATABASE miniflux OWNER TO miniflux");
    assert_eq!(
        st, "fail",
        "L-OPS-044: a superuser's database passed: {detail}"
    );
    assert!(detail.contains("miniflux"), "L-OPS-044: {detail}");
    let (st, detail) = s.check("db-isolation");
    assert_eq!(st, "pass", "L-OPS-044: {detail}");
}

fn every_redis_is_its_clients(s: &Stack, env: &[(&str, &str)]) {
    s.step(
        "L-ISO-083, L-EGR-054",
        "each Redis is on one network with its one client, wants its password, and no other client (nor the gateway) reaches it",
    );
    for (_, redis, network) in REDIS_CLIENTS {
        assert_eq!(
            s.network_names(redis),
            vec![network.to_string()],
            "L-EGR-054: {redis}'s networks"
        );
        let out = s.compose(&[], &[], &["exec", "-T", redis, "redis-cli", "ping"]);
        let text = format!(
            "{}{}",
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr)
        );
        assert!(
            text.contains("NOAUTH"),
            "L-ISO-083: {redis} answers without its password: {text}"
        );
    }
    let address = |redis: &str, network: &str| {
        s.networks_of(redis)[network]["IPAddress"]
            .as_str()
            .unwrap_or_else(|| panic!("{redis} has no address on {network}"))
            .to_string()
    };
    for (client, own, _) in REDIS_CLIENTS {
        let mut targets = vec![(own.to_string(), 6379)];
        for (_, other, network) in REDIS_CLIENTS.iter().filter(|r| r.1 != own) {
            targets.push((other.to_string(), 6379));
            targets.push((address(other, network), 6379));
        }
        let got = s.probe_many(client, &targets);
        assert!(
            got[0],
            "control: {client} can't reach {own}, so the probe is broken"
        );
        for ((t, _), ok) in targets.iter().zip(&got).skip(1) {
            assert!(!ok, "L-EGR-054: {client} reached {t}");
        }
    }
    let targets: Vec<(String, u16)> = REDIS_CLIENTS
        .iter()
        .map(|(_, r, n)| (address(r, n), 6379))
        .collect();
    assert!(
        s.probe_many("gateway", &targets).iter().all(|ok| !ok),
        "L-EGR-054: the gateway reached a Redis"
    );

    s.step(
        "L-OPS-040, L-OPS-043",
        "a second `sesh up` on a fresh install moves no ownership, no network and no login rule, and says nothing of them",
    );
    let owners = || {
        DB_ROLES
            .iter()
            .filter(|r| r.1 != "gateway")
            .map(|r| s.sql_in(r.1, NOT_OWNED_SQL))
            .collect::<Vec<_>>()
    };
    let rules = || {
        s.sql("SELECT string_agg(coalesce(address, '') || coalesce(user_name[1], ''), ',' ORDER BY line_number) FROM pg_hba_file_rules")
    };
    let (before, rules_before) = (owners(), rules());
    let again = s.up(env);
    assert!(
        !again.contains("network") && !again.contains("login rules"),
        "L-OPS-043: a second `sesh up` changed networks or rules: {again}"
    );
    assert_eq!(owners(), before, "L-OPS-040: ownership moved");
    assert_eq!(rules(), rules_before, "L-OPS-043: the login rules moved");
    assert!(!s.network_exists("default"), "L-OPS-043: sesh_default");
    for svc in ["db-isolation", "services-healthy", "network-layout"] {
        let (st, detail) = s.check(svc);
        assert_eq!(st, "pass", "L-OPS-042: {svc}: {detail}");
    }
}

fn ports_are_on_loopback(s: &Stack) {
    s.step(
        "L-EGR-012, L-OPS-048",
        "every published port is on loopback, the host's other address refuses them, and a healthy stack's doctor passes in under 30 s",
    );
    let started = std::time::Instant::now();
    let (ok, checks) = s.doctor();
    assert!(
        started.elapsed() < Duration::from_secs(30),
        "L-OPS-048: doctor took {:?}",
        started.elapsed()
    );
    assert!(ok, "L-OPS-048: doctor failed on a healthy stack: {checks}");
    assert_eq!(
        status_of(&checks, "ports-loopback"),
        "pass",
        "L-EGR-012: {checks}"
    );
    if let Some(ip) = non_loopback_ip() {
        for port in [3000, 4000, 7002, 7005, 8090] {
            let addr = format!("{ip}:{port}").parse().unwrap();
            assert!(
                std::net::TcpStream::connect_timeout(&addr, Duration::from_secs(2)).is_err(),
                "L-EGR-012: {ip}:{port} accepted a connection"
            );
        }
    }

    s.step(
        "L-OPS-048, L-EGR-012",
        "a port published beyond loopback fails ports-loopback, naming it, within 30 s",
    );
    let file = s.dir.join("open-port.yaml");
    std::fs::write(
        &file,
        "services:\n  webui-port:\n    ports:\n      - \"0.0.0.0:3001:8080\"\n",
    )
    .unwrap();
    let out = s.compose(&[&file], &[], &["up", "-d", "--wait", "webui-port"]);
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let started = std::time::Instant::now();
    let (ok, checks) = s.doctor();
    assert!(
        started.elapsed() < Duration::from_secs(30),
        "L-OPS-048: doctor took {:?}",
        started.elapsed()
    );
    assert!(!ok, "L-OPS-048: doctor passed with an open port");
    let (st, detail) = check_of(&checks, "ports-loopback");
    assert_eq!(st, "fail", "L-EGR-012: {detail}");
    assert!(
        detail.contains("webui-port") && detail.contains("3001"),
        "L-EGR-012: {detail}"
    );
    s.compose_ok(&["up", "-d", "--wait", "webui-port"]);
    let _ = std::fs::remove_file(&file);
    assert_eq!(s.check("ports-loopback").0, "pass", "L-EGR-012: put right");
}

fn rotations(s: &Stack, env: &[(&str, &str)]) {
    s.step(
        "L-OPS-022",
        "Postgres's, the gateway's two database logins', Miniflux's, SearXNG's and the eval's secrets rotate; after each, the services that use them work",
    );
    let admin = std::cell::RefCell::new(s.webui_admin());
    s.rotate_each(
        env,
        &[
            "POSTGRES_PASSWORD",
            "GATEWAY_DB_PASSWORD",
            "SWEEPER_DB_PASSWORD",
            "MINIFLUX_DB_PASSWORD",
            "MINIFLUX_ADMIN_PASSWORD",
            "SEARXNG_SECRET",
            "EVAL_ROUTER_KEY",
        ],
        |name| {
            // The gateway's database, Miniflux through the gateway, and a
            // chat through Open WebUI, the router and the runtime.
            s.sesh_ok(&["rules", "list", "sam"]);
            s.sesh_ok(&["news", "list", "sam"]);
            let a = relay_text(s, "[agent:web] the varden beacon?");
            assert!(
                a.starts_with("Found: "),
                "L-OPS-022: sam's agent after rotating {name}: {a}"
            );
            let (st, _) = call(
                "GET",
                &format!("{WEBUI}/api/models"),
                Some(&admin.borrow()),
                None,
            );
            if st != 200 {
                *admin.borrow_mut() = s.webui_admin();
            }
            let (st, body) = call(
                "POST",
                &format!("{WEBUI}/api/chat/completions"),
                Some(&admin.borrow()),
                Some(json!({"model": "agent-main", "stream": false,
                    "messages": [{"role": "user", "content": "hello"}]})),
            );
            assert_eq!(
                st, 200,
                "L-OPS-022: the admin's chat after rotating {name}: {body}"
            );
            s.assert_services_healthy(&format!("after rotating {name}"));
            for (role, db, _, _) in DB_ROLES {
                assert!(
                    s.psql_as(role, db, "SELECT 1").0,
                    "L-OPS-022: {role} can't open {db} after rotating {name}"
                );
            }
            if name == "EVAL_ROUTER_KEY" {
                assert_eq!(
                    chat("agent-main", &s.secret("EVAL_ROUTER_KEY")).0,
                    200,
                    "L-OPS-022: the eval's new key"
                );
            }
        },
    );
}

/// sam's chat with sam's agent through the relay, as Open WebUI sends it:
/// the reply's text.
fn relay_text(s: &Stack, text: &str) -> String {
    let (st, body) = s.relay(
        SAM,
        &s.webui_id("sam"),
        json!({"model": SAM, "stream": false, "messages": [{"role": "user", "content": text}]}),
    );
    assert_eq!(st, 200, "{body}");
    let v: Value = serde_json::from_str(&body).unwrap_or(Value::Null);
    v.pointer("/choices/0/message/content")
        .and_then(Value::as_str)
        .unwrap_or_else(|| panic!("no reply: {body}"))
        .to_string()
}

/// The eval beside the stack, as an operator runs it: through the
/// household's router with `EVAL_ROUTER_KEY`, once, against the agent
/// script's passing side. The suite's own proof (two runs alike, the
/// failing script, an interrupt, the saved files) is `eval_stack`'s,
/// which needs no household.
fn the_eval_beside_the_stack(s: &Stack) -> Vec<String> {
    let agents_before = s.sesh_ok(&["agent", "list"]);
    let last_before = s.sql("SELECT coalesce(max(id), 0) FROM audit");

    s.step(
        "L-ISO-087, L-OPS-053",
        "`sesh eval` through the household's router passes every task, leaves the stack's agents and audit log as they were, and its project is gone",
    );
    let (code, pass, printed) = eval_json(s, &[]);
    assert_eq!(code, 0, "L-ISO-087: {pass}");
    let tasks = reasons(&pass);
    assert!(tasks.len() >= 28, "L-ISO-087: {} tasks", tasks.len());
    assert!(tasks.iter().all(|t| t.1), "L-ISO-087: {tasks:?}");
    assert!(
        eval_project_gone(),
        "L-OPS-053: the eval project was left running"
    );
    assert_eq!(
        s.sesh_ok(&["agent", "list"]),
        agents_before,
        "L-ISO-087: the agents changed"
    );
    // Nothing the eval did is in the stack's audit log. One writer may
    // land a row here on its own: the agent port's count of failed logins
    // (`agents/auth.rs`), for a window opened before the eval, which the
    // gateway's minutely sweep writes once the window closes. The doctor
    // makes those itself (gateway-healthy: a request with no token, which
    // the steps before run three times), and the window's first failure
    // was written at once, before the eval, from the same source. A login
    // the eval failed from anywhere else, or any other row, counts.
    let unexplained = s.sql(&format!(
        "SELECT count(*) FROM audit a WHERE a.id > {last_before} AND NOT ( \
           a.actor = 'core' AND a.outcome = 'refused' AND a.agent IS NULL \
           AND a.owner IS NULL AND a.run IS NULL AND a.feature IS NULL \
           AND a.reason LIKE '% more failed logins from %' \
           AND EXISTS (SELECT FROM audit f WHERE f.id <= {last_before} \
             AND f.actor = 'core' AND f.outcome = 'refused' AND f.agent IS NULL \
             AND f.reason IN ('missing token', 'unknown token') \
             AND f.args_summary->>'source' = a.args_summary->>'source'))"
    ));
    assert_eq!(
        unexplained,
        "0",
        "L-ISO-087: the stack's audit log changed during the eval; the rows since (id, at, actor, agent, owner, feature, action, outcome): {}",
        s.sql(&format!(
            "SELECT id, at, actor, agent, owner, feature, action, outcome \
             FROM audit WHERE id > {last_before} ORDER BY id"
        ))
    );
    note(&format!(
        "   rows added during the eval: {} (each the gateway's count of failed logins)",
        s.sql(&format!(
            "SELECT count(*) FROM audit WHERE id > {last_before}"
        ))
    ));
    vec![printed]
}
