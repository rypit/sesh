//! Executable checks for two of the constitution's principles (specs/020
//! research.md R7, R8; ADR 0026). They read the gateway's and the CLI's
//! sources (the part before each file's tests), so they run in `make
//! check` with no Docker.
//!
//! - VIII: each adopted component is reached through exactly one module.
//! - VI: agent-written content never becomes configuration: settings,
//!   agents and users are loaded only by their loaders, from files sesh
//!   writes; standing rules are written only by the person's approval page
//!   and the operator's admin API.
//!
//! Each check is a function over (file, code) pairs, so the tests below
//! also show it failing on a planted violation.

use std::path::{Path, PathBuf};

/// (file relative to its crate's `src/`, the code before its tests).
type Sources = Vec<(String, String)>;

fn sources(krate: &str) -> Sources {
    fn walk(root: &Path, dir: &Path, out: &mut Sources) {
        for e in std::fs::read_dir(dir).unwrap().flatten() {
            let p = e.path();
            if p.is_dir() {
                walk(root, &p, out);
            } else if p.extension().is_some_and(|x| x == "rs") {
                let text = std::fs::read_to_string(&p).unwrap();
                let code = text.split("#[cfg(test)]").next().unwrap().to_string();
                let name = p.strip_prefix(root).unwrap().display().to_string();
                // A file of tests alone (`tests.rs`, the core's test
                // harness) is test code throughout.
                if name.ends_with("tests.rs") || name.starts_with("core/testing/") {
                    continue;
                }
                out.push((name, code));
            }
        }
    }
    let root: PathBuf = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join(krate)
        .join("src");
    let mut out = vec![];
    walk(&root, &root, &mut out);
    assert!(!out.is_empty(), "no sources for {krate}");
    out
}

/// An adopted component: what shows sesh's code reaching it, and the one
/// module allowed to in each crate (a trailing `/` allows a folder).
struct Component {
    name: &'static str,
    markers: &'static [&'static str],
    gateway: &'static [&'static str],
    cli: &'static [&'static str],
}

/// The component map (research.md R8). Markers are each component's own
/// API: its paths, hosts, or the gateway's settings field for its address.
/// The OpenAI-compatible API (`/v1/chat/completions`, `/v1/models`) is the
/// inference interface (principle IX), not a component's own, and is left
/// out; so are `sesh-core`'s defaults, the layout and the Compose
/// renderers, which name hosts to wire them, never reach them.
const COMPONENTS: &[Component] = &[
    Component {
        name: "Miniflux",
        markers: &[
            "/v1/feeds",
            "/v1/me",
            "/v1/discover",
            "/v1/entries",
            "/v1/categories",
        ],
        gateway: &["connectors/feeds.rs"],
        cli: &[],
    },
    Component {
        name: "Paperless",
        markers: &[
            "/api/documents",
            "/api/token/",
            "/api/tags",
            "/api/tasks",
            "/api/users/",
            "/api/groups",
        ],
        gateway: &["connectors/docs.rs"],
        cli: &[],
    },
    Component {
        name: "Infisical",
        markers: &[
            "/api/v1/auth/universal-auth",
            "/api/v4/secrets",
            "/api/v3/secrets",
            "/api/v1/admin/bootstrap",
            "/api/v1/projects",
            "/api/v1/identities",
            "/api/v2/organizations",
        ],
        // The core's seam (specs/037), beside the old one until it goes.
        gateway: &["secrets.rs", "core/seams/secrets.rs"],
        cli: &["infisical.rs"],
    },
    Component {
        name: "SearXNG, Kiwix, Open-Meteo and Nominatim",
        markers: &["u.searxng", "u.kiwix", "u.open_meteo", "u.nominatim"],
        gateway: &["connectors/mod.rs"],
        cli: &[],
    },
    // specs/036 (ADR 0042): Google is removed for now. Its markers stay
    // with no module allowed to hold them, so any reach fails.
    Component {
        name: "Google (removed, ADR 0042)",
        markers: &["googleapis.com", "accounts.google.com"],
        gateway: &[],
        cli: &[],
    },
    // specs/026 (ADR 0033): the gateway reaches the alias router for
    // models only through its model channel.
    Component {
        name: "the alias router (the gateway's model channel)",
        markers: &[
            "SESH_CHANNEL_KEY",
            "/v1/embeddings",
            "/v1/rerank",
            "X-Sesh-Purpose",
        ],
        // The core's seam (specs/037), beside the old one until it goes.
        gateway: &["model.rs", "main.rs", "core/seams/model.rs"],
        cli: &[],
    },
    Component {
        name: "the browser (CDP)",
        markers: &["/json/version", "Page.navigate", "Runtime.evaluate"],
        gateway: &["browser/"],
        cli: &[],
    },
    Component {
        name: "ntfy",
        // A publish body's action, and the server's configuration.
        markers: &[
            "Notifier::Ntfy",
            "auth-default-access",
            "\"action\": \"view\"",
        ],
        gateway: &["notify.rs", "core/seams/ntfy.rs"],
        cli: &["ntfy.rs"],
    },
    Component {
        name: "LiteLLM's admin API",
        markers: &["/key/generate", "/key/update", "/key/delete", "/key/info"],
        gateway: &[],
        cli: &["up/mod.rs"],
    },
    Component {
        name: "Open WebUI",
        // specs/022 (ADR 0029): the gateway posts into a person's chats,
        // through its one module; the CLI still does the admin's work.
        markers: &[
            "/api/v1/auths",
            "/api/v1/models",
            "/api/v1/users",
            "/api/v1/chats",
            // specs/028 (ADR 0036): a person's files, as that person.
            "/api/v1/files",
        ],
        // specs/037: the core's seam, and its test fake beside it.
        gateway: &["webui_chats.rs", "core/seams/webui.rs", "core/seams/webui/"],
        cli: &["webui.rs"],
    },
    // specs/019: the agent runtime is configured only by `runtime.rs`
    // (its image, its service, its environment).
    Component {
        name: "the agent runtime",
        markers: &["SESH_RUNTIME_IMAGE", "sesh-runtime:dev", "SESH_API_KEY={"],
        gateway: &[],
        cli: &["runtime.rs"],
    },
    // specs/025 (ADR 0032): the test-only inference stack is
    // configured only by `inference_stack.rs` (its image, its service, its ports).
    Component {
        name: "the inference stack",
        markers: &["sesh-inference:dev", "compose.inference.yaml"],
        gateway: &[],
        cli: &["inference_stack.rs"],
    },
];

fn allowed(file: &str, modules: &[&str]) -> bool {
    modules
        .iter()
        .any(|m| file == *m || (m.ends_with('/') && file.starts_with(m)))
}

/// Every reach outside a component's module: (component, marker, file).
fn stray_reaches(krate: &str, srcs: &Sources) -> Vec<String> {
    let mut out = vec![];
    for c in COMPONENTS {
        let modules = if krate == "sesh-gateway" {
            c.gateway
        } else {
            c.cli
        };
        for (file, code) in srcs {
            for m in c.markers {
                if code.contains(m) && !allowed(file, modules) {
                    out.push(format!("{}: {m} in {krate}/src/{file}", c.name));
                }
            }
        }
    }
    out
}

/// The gateway's modules that may build an HTTP client: one per
/// component (and the executor, sesh's own).
const CLIENT_MODULES: &[&str] = &[
    "connectors/mod.rs",
    "connectors/feeds.rs",
    "connectors/docs.rs",
    "secrets.rs",
    "notify.rs",
    "browser/cdp.rs",
    "relay.rs",
    "webui_chats.rs",
    "model.rs",
    "main.rs",
    // The core's seams, and a feature's way out to the services it
    // declares (specs/037: `cx.outside`).
    "core/seams/secrets.rs",
    "core/seams/model.rs",
    "core/seams/ntfy.rs",
    "core/seams/webui.rs",
    "core/seams/runtime.rs",
    "core/seams/executor.rs",
    "core/outside.rs",
];

fn stray_clients(srcs: &Sources) -> Vec<String> {
    srcs.iter()
        .filter(|(f, code)| {
            (code.contains("reqwest::Client::builder()") || code.contains("reqwest::Client::new()"))
                && !CLIENT_MODULES.contains(&f.as_str())
        })
        .map(|(f, _)| format!("an HTTP client in sesh-gateway/src/{f}"))
        .collect()
}

#[test]
fn each_adopted_component_is_reached_through_one_module() {
    // Principle VIII (specs/020 FR-023).
    let gw = sources("sesh-gateway");
    let cli = sources("sesh-cli");
    let mut found = stray_reaches("sesh-gateway", &gw);
    found.extend(stray_reaches("sesh-cli", &cli));
    found.extend(stray_clients(&gw));
    assert!(found.is_empty(), "principle VIII: {found:#?}");
    // Every declared module exists, and holds a marker: the map is real.
    for c in COMPONENTS {
        for (krate, srcs, modules) in [("sesh-gateway", &gw, c.gateway), ("sesh-cli", &cli, c.cli)]
        {
            for m in modules {
                assert!(
                    srcs.iter()
                        .any(|(f, code)| allowed(f, &[m])
                            && c.markers.iter().any(|k| code.contains(k))),
                    "{}: {krate}/src/{m} doesn't reach it; update the map",
                    c.name
                );
            }
        }
    }
}

#[test]
fn a_second_module_reaching_a_component_fails() {
    let planted: Sources = vec![
        ("connectors/feeds.rs".into(), "c.get(\"/v1/feeds\")".into()),
        (
            "pages/feeds.rs".into(),
            "http.get(format!(\"{base}/v1/feeds\"))".into(),
        ),
        ("pages/new.rs".into(), "reqwest::Client::new()".into()),
    ];
    let found = stray_reaches("sesh-gateway", &planted);
    assert_eq!(
        found,
        vec!["Miniflux: /v1/feeds in sesh-gateway/src/pages/feeds.rs"]
    );
    assert_eq!(
        stray_clients(&planted),
        vec!["an HTTP client in sesh-gateway/src/pages/new.rs"]
    );
}

/// Where configuration is loaded, or a standing rule written, outside the
/// modules that may (principle VI).
fn stray_trust(srcs: &Sources) -> Vec<String> {
    // (what, where it may appear)
    let rules: &[(&str, &[&str])] = &[
        // The gateway's settings: only from its own file, at start.
        ("toml::from_str", &["main.rs"]),
        ("GatewaySettings>(", &[]),
        ("from_value::<GatewaySettings", &[]),
        // Agents and users: only from the files `sesh` writes.
        ("AgentsFile::load", &["lib.rs"]),
        ("UsersFile::load", &["lib.rs"]),
        // Standing rules: only the person's page and the operator's API.
        ("rules.insert(", &["pages/approve.rs", "pages/policy.rs"]),
        ("rules.revoke(", &["pages/approve.rs", "pages/policy.rs"]),
        ("INSERT INTO policy_rules", &["policy.rs"]),
        ("UPDATE policy_rules", &["policy.rs"]),
    ];
    let mut out = vec![];
    for (file, code) in srcs {
        for (what, may) in rules {
            if code.contains(what) && !may.contains(&file.as_str()) {
                out.push(format!("{what} in sesh-gateway/src/{file}"));
            }
        }
    }
    out
}

#[test]
fn configuration_and_rules_come_only_from_their_owners() {
    // Principle VI (specs/020 FR-021): memory, documents, feeds and model
    // output reach the gateway through connectors, which never load
    // settings or write rules.
    let found = stray_trust(&sources("sesh-gateway"));
    assert!(found.is_empty(), "principle VI: {found:#?}");
    let planted: Sources = vec![
        (
            "connectors/memory.rs".into(),
            "let s: GatewaySettings = toml::from_str(&fact)?;".into(),
        ),
        (
            "connectors/docs.rs".into(),
            "gw.rules.insert(&rule).await".into(),
        ),
    ];
    assert_eq!(
        stray_trust(&planted),
        vec![
            "toml::from_str in sesh-gateway/src/connectors/memory.rs",
            "rules.insert( in sesh-gateway/src/connectors/docs.rs",
        ]
    );
}

/// What the identity block's module may not touch (specs/024 FR-008): it
/// is a pure function of its arguments.
const IDENTITY_FORBIDDEN: &[&str] = &[
    "std::fs",
    "std::env",
    "std::net",
    "std::process",
    "read_to_string",
    "reqwest",
    "tokio",
    "SystemTime",
    "Instant",
];

/// Where `identity::block` may be called (the relay and the eval), and
/// where an agent's display name may be read (specs/024 contracts,
/// "Where the display name is shown").
const BLOCK_CALLERS: &[(&str, &[&str])] = &[
    (
        "sesh-gateway",
        &["relay.rs", "core/runs/scheduler.rs", "core/relay/mod.rs"],
    ),
    ("sesh-cli", &["eval/"]),
];
const SHOWN_READERS: &[(&str, &[&str])] = &[
    ("sesh-core", &["lib.rs", "identity.rs"]),
    (
        "sesh-gateway",
        &[
            "approvals/mod.rs",
            "pages/my_memories.rs",
            "pages/schedules_card.rs",
            "schedule/run.rs",
            "browser/live.rs",
            "core/runs/post.rs",
            "core/notify.rs",
            "core/agents/status.rs",
        ],
    ),
    ("sesh-cli", &["webui.rs", "agent.rs"]),
];

/// Uses of `what` outside the files `map` allows, per crate.
fn stray_uses(what: &[&str], map: &[(&str, &[&str])], srcs: &[(&str, Sources)]) -> Vec<String> {
    let mut out = vec![];
    for (krate, files) in srcs {
        let may = map
            .iter()
            .find(|(k, _)| k == krate)
            .map(|(_, m)| *m)
            .unwrap_or(&[]);
        for (file, code) in files {
            for w in what {
                if code.contains(w) && !allowed(file, may) {
                    out.push(format!("{w} in {krate}/src/{file}"));
                }
            }
        }
    }
    out
}

#[test]
fn the_identity_block_comes_only_from_its_inputs_and_its_callers() {
    // Principle VI (specs/024 FR-003, FR-008, ADR 0031).
    let core = sources("sesh-core");
    let identity = core
        .iter()
        .find(|(f, _)| f == "identity.rs")
        .expect("sesh-core/src/identity.rs");
    for f in IDENTITY_FORBIDDEN {
        assert!(!identity.1.contains(f), "identity.rs uses {f}");
    }
    let all = [
        ("sesh-core", core.clone()),
        ("sesh-gateway", sources("sesh-gateway")),
        ("sesh-cli", sources("sesh-cli")),
        ("sesh-stub-llm", sources("sesh-stub-llm")),
    ];
    let calls = ["identity::block(", "identity::block_with("];
    let no_core: Vec<(&str, Sources)> = all[1..].to_vec();
    let found = stray_uses(&calls, BLOCK_CALLERS, &no_core);
    assert!(found.is_empty(), "the block's callers: {found:#?}");
    let found = stray_uses(&[".shown()"], SHOWN_READERS, &all);
    assert!(found.is_empty(), "the display name's readers: {found:#?}");

    // Each check fails on a planted violation.
    let planted = [(
        "sesh-gateway",
        vec![
            (
                "connectors/memory.rs".to_string(),
                "let b = sesh_core::identity::block(&a, &u, now, None, Kind::Chat);".to_string(),
            ),
            (
                "auth.rs".to_string(),
                "agents.iter().find(|a| a.shown() == name)".to_string(),
            ),
            (
                "relay.rs".to_string(),
                "identity::block(a, u, t, z, k)".to_string(),
            ),
        ],
    )];
    assert_eq!(
        stray_uses(&calls, BLOCK_CALLERS, &planted),
        vec!["identity::block( in sesh-gateway/src/connectors/memory.rs"]
    );
    assert_eq!(
        stray_uses(&[".shown()"], SHOWN_READERS, &planted),
        vec![".shown() in sesh-gateway/src/auth.rs"]
    );
}

#[test]
fn the_context_heading_is_one_text_everywhere() {
    // specs/037: the gateway writes the turn's context under it, and the
    // runtime finds the block by it.
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("..").join("..");
    let context = std::fs::read_to_string(root.join("runtime/src/context.js")).unwrap();
    assert!(
        context.contains(&format!("\"{}\"", sesh_core::CONTEXT_HEADER)),
        "runtime/src/context.js's HEADER is not sesh_core::CONTEXT_HEADER"
    );
    // The memory heading the stub and the eval still read (until memory is
    // a feature, T017).
    let stub = std::fs::read_to_string(root.join("crates/sesh-stub-llm/src/main.rs")).unwrap();
    let prefix = stub
        .split("const MEMORY_HEADER: &str = \"")
        .nth(1)
        .and_then(|r| r.split('"').next())
        .expect("the stub's MEMORY_HEADER");
    assert!(
        prefix.len() > 20 && sesh_core::MEMORY_HEADER.starts_with(prefix),
        "the stub looks for {prefix:?}"
    );
}
