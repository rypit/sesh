//! Executable checks for the constitution's principles and for the
//! gateway's two parts (specs/020 research.md R7, R8; ADR 0026; specs/037,
//! ADR 0043 d1, d9, d17). They read the gateway's and the CLI's sources
//! (the part before each file's tests), so they run in `make check` with
//! no Docker.
//!
//! - VIII: each adopted component is reached through exactly one module:
//!   the core's seam (`core/seams/`), or a feature's own (in its folder).
//! - VI: agent-written content never becomes configuration: settings,
//!   agents and users are loaded only by their loaders, from files sesh
//!   writes; standing rules are written only by the core's rules store.
//! - The layers (ADR 0043 d1, d17): no file under `core/` names a
//!   feature; no feature names another; nothing outside `core/data`
//!   connects to Postgres; nothing outside `core/audit` writes the audit
//!   log.
//! - Each of four things has one place (specs/112, ADR 0107): a state's
//!   words live in its module, a feature's context is opened by
//!   `Kernel::with_cx`, and no audit write's failure is discarded.
//!
//! Each check is a function over (file, code) pairs, so the tests below
//! also show it failing on a planted violation.

use std::path::{Path, PathBuf};

/// (file relative to its crate's `src/`, the code before its tests).
type Sources = Vec<(String, String)>;

/// Where a file is, for a check's message: a file of the gateway's by
/// its short name (specs/116: `core/…` is the core crate's, `features/<id>/…`
/// a feature crate's), any other by its crate.
fn place(krate: &str, file: &str) -> String {
    if krate == PROGRAM_CRATE {
        format!("the gateway's {file}")
    } else {
        format!("{krate}/src/{file}")
    }
}

fn sources(krate: &str) -> Sources {
    read_sources(krate, |text| before_tests(text).to_string())
}

/// A crate's Rust files as (short name, what `code_of` keeps of the
/// text). The gateway is four places since specs/116 (its core's crate,
/// a crate a feature, the list's crate, the program), read under the
/// short names they had as folders of one crate ([`gateway_places`]);
/// any other crate is its `src/`. A file of tests alone is left out
/// ([`test_code`]).
fn read_sources(krate: &str, code_of: fn(&str) -> String) -> Sources {
    fn walk(root: &Path, dir: &Path, prefix: &str, code_of: fn(&str) -> String, out: &mut Sources) {
        for e in std::fs::read_dir(dir).unwrap().flatten() {
            let p = e.path();
            if p.is_dir() {
                walk(root, &p, prefix, code_of, out);
            } else if p.extension().is_some_and(|x| x == "rs") {
                let rest = p.strip_prefix(root).unwrap().display().to_string();
                let name = format!("{prefix}{rest}");
                if test_code(&name) {
                    continue;
                }
                let text = std::fs::read_to_string(&p).unwrap();
                out.push((name, code_of(&text)));
            }
        }
    }
    let places = if krate == PROGRAM_CRATE {
        gateway_places()
    } else {
        vec![(crates_dir().join(krate).join("src"), String::new())]
    };
    let mut out = vec![];
    for (root, prefix) in places {
        let before = out.len();
        walk(&root, &root, &prefix, code_of, &mut out);
        assert!(out.len() > before, "no sources under {}", root.display());
    }
    out
}

/// `text` up to its own tests: the first `#[cfg(test)]` that opens a
/// module written in the file (`mod tests {`). A `#[cfg(test)]` on a
/// module kept in another file (`mod tests;`), on a field or on a
/// function ends nothing: the code after it is the file's own. (Until
/// specs/113 a file was read only up to its first `#[cfg(test)]`, so a
/// file that names its tests' module at the top was not read at all.)
fn before_tests(text: &str) -> &str {
    let mark = "#[cfg(test)]";
    let mut from = 0;
    while let Some(i) = text[from..].find(mark) {
        let at = from + i;
        let mut rest = text[at + mark.len()..].trim_start();
        // `pub mod`, `pub(crate) mod`.
        if let Some(r) = rest.strip_prefix("pub") {
            let r = r.trim_start();
            rest = match r.strip_prefix('(').and_then(|r| r.split_once(')')) {
                Some((_, after)) => after.trim_start(),
                None => r,
            };
        }
        let inline = rest.strip_prefix("mod ").is_some_and(|m| {
            m.trim_start_matches(|c: char| c.is_ascii_alphanumeric() || c == '_')
                .trim_start()
                .starts_with('{')
        });
        if inline {
            return &text[..at];
        }
        from = at + mark.len();
    }
    text
}

#[test]
fn a_file_is_read_up_to_its_inline_test_module_and_no_sooner() {
    // specs/113: a `#[cfg(test)]` on a module kept in another file, on
    // a field or on a function is the file's own code going on.
    for (text, read) in [
        (
            "fn a() {}\n#[cfg(test)]\nmod tests {\n let x = \"job\";\n}",
            "fn a() {}\n",
        ),
        (
            "fn a() {}\n#[cfg(test)]\npub(crate) mod tests {\n}\nfn b() {}",
            "fn a() {}\n",
        ),
        ("#[cfg(test)]\npub mod fakes {\n}", ""),
        (
            "#[cfg(test)]\nmod tests;\nfn a() { let x = \"job\"; }",
            "#[cfg(test)]\nmod tests;\nfn a() { let x = \"job\"; }",
        ),
        (
            "struct S {\n #[cfg(test)]\n seen: u8,\n}\n#[cfg(test)]\nfn only() {}\nfn b() {}",
            "struct S {\n #[cfg(test)]\n seen: u8,\n}\n#[cfg(test)]\nfn only() {}\nfn b() {}",
        ),
        (
            "#[cfg(test)]\nmod tests;\nfn a() {}\n#[cfg(test)]\nmod more {\n}",
            "#[cfg(test)]\nmod tests;\nfn a() {}\n",
        ),
    ] {
        assert_eq!(before_tests(text), read, "{text}");
    }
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
        // The news feature's own seam (ADR 0043 d9, d27).
        gateway: &["features/news/client.rs"],
        cli: &[],
    },
    // sesh's own untrusted component around Tesseract, Poppler, ExifTool
    // and libheif (specs/106, ADR 0102): the core's seam, for `files`.
    Component {
        name: "the converter",
        markers: &["/read?kind=", "/strip?kind="],
        gateway: &["core/seams/converter.rs"],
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
        // The core's seam (ADR 0043 d9).
        gateway: &["core/seams/secrets.rs"],
        cli: &["infisical.rs"],
    },
    // ADR 0043 d14: four features, each with its own seam to its own
    // service. Each marker is the service's default address or its API.
    Component {
        name: "SearXNG",
        markers: &["http://searxng:8080"],
        gateway: &["features/web/client.rs"],
        cli: &[],
    },
    Component {
        name: "Kiwix",
        markers: &["http://kiwix:8080", "/content/"],
        gateway: &["features/wiki/client.rs"],
        cli: &[],
    },
    Component {
        name: "Open-Meteo",
        markers: &["api.open-meteo.com", "/v1/forecast"],
        gateway: &["features/weather/client.rs"],
        cli: &[],
    },
    // ADR 0051: the shared map lookup, the core's seam for the features
    // that find a place by its name (places, weather).
    Component {
        name: "Nominatim",
        markers: &["nominatim.openstreetmap.org", "jsonv2"],
        gateway: &["core/seams/geocode.rs"],
        cli: &[],
    },
    // specs/098 (ADR 0094): FOSSGIS's public OSRM servers, held by the
    // directions feature's own seam.
    Component {
        name: "OSRM",
        markers: &["routing.openstreetmap.de", "/route/v1/"],
        gateway: &["features/directions/client.rs"],
        cli: &[],
    },
    // specs/098 (ADR 0095): MapLibre GL JS, vendored and served by the
    // core's one module for a card's map, which alone also names
    // OpenFreeMap, whose tiles the person's browser fetches.
    Component {
        name: "MapLibre GL JS",
        markers: &["maplibre-gl"],
        gateway: &["core/cards/map.rs"],
        cli: &[],
    },
    Component {
        name: "OpenFreeMap",
        markers: &["tiles.openfreemap.org"],
        gateway: &["core/cards/map.rs"],
        cli: &[],
    },
    // specs/039 (ADR 0045 d5): Google's hosted MCP server for Calendar,
    // held by the one feature that maps its tools.
    Component {
        name: "Google Calendar's MCP server",
        markers: &["calendarmcp.googleapis.com", "googleapis.com/auth/calendar"],
        gateway: &["features/google_calendar/client.rs"],
        cli: &[],
    },
    // specs/039 (ADR 0045 d5, d6): Google's OAuth endpoints, held by the
    // core's one seam for a person's grant. With them, the Cloud
    // console's pages where a person makes their client (specs/096, ADR
    // 0092 d6): the gateway reaches none of them, the connect card opens
    // them on the person's press, and no other module may hold one.
    Component {
        name: "Google's OAuth endpoints",
        markers: &[
            "accounts.google.com",
            "oauth2.googleapis.com",
            "console.cloud.google.com",
        ],
        gateway: &["core/seams/oauth.rs"],
        cli: &[],
    },
    // specs/040 (ADR 0045 d5): Google's hosted MCP servers for Drive and
    // for Docs. Drive's is the core's shared seam (specs/087, ADR 0083):
    // google_docs maps its tools, Sheets and Slides ask it a file's owner.
    Component {
        name: "Google Drive's MCP server",
        markers: &["drivemcp.googleapis.com", "googleapis.com/auth/drive"],
        gateway: &["core/seams/google_drive.rs"],
        cli: &[],
    },
    Component {
        name: "Google Docs' MCP server",
        markers: &["docsmcp.googleapis.com", "googleapis.com/auth/documents"],
        gateway: &["features/google_docs/client.rs"],
        cli: &[],
    },
    // specs/041 (ADR 0045 d5): Google's hosted MCP server for Gmail,
    // held by the one feature that maps its tools.
    Component {
        name: "Gmail's MCP server",
        markers: &["gmailmcp.googleapis.com", "googleapis.com/auth/gmail"],
        gateway: &["features/google_mail/client.rs"],
        cli: &[],
    },
    // specs/045 (ADR 0047 d1): Google's hosted MCP server for Sheets,
    // held by the one feature that maps its tools.
    Component {
        name: "Google Sheets' MCP server",
        markers: &[
            "sheetsmcp.googleapis.com",
            "googleapis.com/auth/spreadsheets",
        ],
        gateway: &["features/google_sheets/client.rs"],
        cli: &[],
    },
    // specs/046 (ADR 0047 d1): Google's hosted MCP server for Slides,
    // held by the one feature that maps its tools.
    Component {
        name: "Google Slides' MCP server",
        markers: &[
            "slidesmcp.googleapis.com",
            "googleapis.com/auth/presentations",
        ],
        gateway: &["features/google_slides/client.rs"],
        cli: &[],
    },
    // specs/043 (ADR 0046 d2, d4): Google's People API, the one REST API
    // of Google's the gateway reaches, held by the one feature that
    // calls it.
    Component {
        name: "Google's People API",
        markers: &["people.googleapis.com", "googleapis.com/auth/contacts"],
        gateway: &["features/google_contacts/client.rs"],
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
        // The core's seam; `main.rs` hands it the gateway's key.
        gateway: &["main.rs", "core/seams/model.rs"],
        cli: &[],
    },
    Component {
        name: "the browser (CDP)",
        markers: &["/json/version", "Page.navigate", "Runtime.evaluate"],
        // The browser feature's own seam (ADR 0043 d9).
        gateway: &["features/browser/cdp.rs"],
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
        gateway: &["core/seams/ntfy.rs"],
        cli: &["ntfy.rs"],
    },
    Component {
        name: "LiteLLM's admin API",
        markers: &["/key/generate", "/key/update", "/key/delete", "/key/info"],
        gateway: &[],
        cli: &["up/mod.rs"],
    },
    Component {
        name: "the chat app's page",
        // specs/123 (ADR 0117): the page's files are served only by the
        // chat app's server, which embeds them and forwards `/api/`.
        markers: &["../../../app/"],
        gateway: &["app.rs"],
        cli: &[],
    },
    // specs/019: the agent runtime is configured only by `runtime.rs`
    // (its image, its service, its environment).
    Component {
        name: "the agent runtime",
        markers: &["SESH_RUNTIME_IMAGE", "sesh-runtime:dev", "SESH_API_KEY={"],
        gateway: &[],
        cli: &["runtime.rs"],
    },
    // specs/090 (ADR 0086): ClearURLs' rules are data, read only by the
    // cleaner; nothing reaches ClearURLs itself.
    Component {
        name: "ClearURLs' rules",
        markers: &["data.min.json", "rules.clearurls.xyz"],
        gateway: &["core/links/clean.rs"],
        cli: &[],
    },
    // specs/025 (ADR 0032): the test-only inference stack is
    // configured only by `inference_stack.rs` (its image, its service, its ports).
    Component {
        name: "the inference stack",
        markers: &["sesh-inference:dev", "compose.inference.yaml"],
        gateway: &[],
        cli: &["inference_stack.rs"],
    },
    // specs/119 (ADR 0113): gitoxide writes each person's folder's
    // history, through the folder store's one module; nothing else in
    // sesh opens a repository.
    Component {
        name: "gitoxide",
        markers: &["gix::", "use gix"],
        gateway: &["core/folders/git.rs"],
        cli: &[],
    },
    // specs/119 (research R9): a schedule's `when:` lines are systemd
    // calendar lines, read by oncalendar through the schedule feature's
    // one module.
    Component {
        name: "oncalendar",
        markers: &["oncalendar::", "use oncalendar"],
        gateway: &["features/schedule/when.rs"],
        cli: &[],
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
                    out.push(format!("{}: {m} in {}", c.name, place(krate, file)));
                }
            }
        }
    }
    out
}

/// The gateway's modules that may build an HTTP client: one per
/// component (and the executor, sesh's own).
const CLIENT_MODULES: &[&str] = &[
    // The core's seams, and a feature's way out to the services it
    // declares (specs/037: `cx.outside`). A feature's own seam is its
    // `client.rs`, built on `cx.outside`, never a client of its own.
    "core/seams/secrets.rs",
    "core/seams/model.rs",
    "core/seams/ntfy.rs",
    // specs/123: the chat app's server, forwarding `/api/` to the
    // gateway's chat listener.
    "app.rs",
    "core/seams/runtime/mod.rs",
    "core/seams/executor.rs",
    // specs/106: the converter, sesh's own like the executor.
    "core/seams/converter.rs",
    // specs/039: the authority a person's grant is made at.
    "core/seams/oauth.rs",
    "core/outside.rs",
];

fn stray_clients(srcs: &Sources) -> Vec<String> {
    srcs.iter()
        .filter(|(f, code)| {
            (code.contains("reqwest::Client::builder()") || code.contains("reqwest::Client::new()"))
                && !CLIENT_MODULES.contains(&f.as_str())
        })
        .map(|(f, _)| format!("an HTTP client in the gateway's {f}"))
        .collect()
}

#[test]
fn each_adopted_component_is_reached_through_one_module() {
    // L-ISO-080, L-EGR-039: principle VIII (specs/020 FR-023), on the
    // core's seams (ADR 0043 d9).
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
                    "{}: {} doesn't reach it; update the map",
                    c.name,
                    place(krate, m)
                );
            }
        }
    }
}

#[test]
fn a_second_module_reaching_a_component_fails() {
    let planted: Sources = vec![
        (
            "core/seams/ntfy.rs".into(),
            "b[\"actions\"] = json!([{\"action\": \"view\"}])".into(),
        ),
        (
            "features/news/actions.rs".into(),
            "http.get(format!(\"{base}/v1/feeds\"))".into(),
        ),
        (
            "core/relay/mod.rs".into(),
            "include_bytes!(\"../../../app/index.html\")".into(),
        ),
        (
            "features/news/client.rs".into(),
            "reqwest::Client::new()".into(),
        ),
        // specs/119: a repository opened beside the folder store's one
        // module, and by that module itself.
        (
            "features/memory/store.rs".into(),
            "let repo = gix::open(dir)?;".into(),
        ),
        (
            "core/folders/git.rs".into(),
            "use gix::ThreadSafeRepository;".into(),
        ),
    ];
    let found = stray_reaches("sesh-gateway", &planted);
    assert_eq!(
        found,
        vec![
            "Miniflux: /v1/feeds in the gateway's features/news/actions.rs",
            "the chat app's page: ../../../app/ in the gateway's core/relay/mod.rs",
            "gitoxide: gix:: in the gateway's features/memory/store.rs",
        ]
    );
    assert_eq!(
        stray_clients(&planted),
        vec!["an HTTP client in the gateway's features/news/client.rs"]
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
        // Agents and users: only from the files `sesh` writes, by the
        // core's directory.
        ("AgentsFile::load", &[]),
        ("UsersFile::load", &[]),
        ("AgentsFile::parse", &["core/directory.rs"]),
        ("UsersFile::parse", &["core/directory.rs"]),
        // Standing rules: only the core's store, reached by the kernel
        // for a person's answer or the operator's command.
        ("INSERT INTO standing_rules", &["core/policy.rs"]),
        ("UPDATE standing_rules", &["core/policy.rs"]),
        ("DELETE FROM standing_rules", &[]),
    ];
    let mut out = vec![];
    for (file, code) in srcs {
        for (what, may) in rules {
            if code.contains(what) && !may.contains(&file.as_str()) {
                out.push(format!("{what} in the gateway's {file}"));
            }
        }
    }
    out
}

#[test]
fn configuration_and_rules_come_only_from_their_owners() {
    // L-UNT-003: principle VI (specs/020 FR-021): memory, documents, feeds and model
    // output reach the gateway through features, which never load
    // settings or write rules.
    let found = stray_trust(&sources("sesh-gateway"));
    assert!(found.is_empty(), "principle VI: {found:#?}");
    let planted: Sources = vec![
        (
            "features/memory/actions.rs".into(),
            "let s: GatewaySettings = toml::from_str(&fact)?;".into(),
        ),
        (
            "features/docs/store.rs".into(),
            "rows.execute(\"INSERT INTO standing_rules (id) VALUES ($1)\", &[&id])".into(),
        ),
    ];
    assert_eq!(
        stray_trust(&planted),
        vec![
            "toml::from_str in the gateway's features/memory/actions.rs",
            "INSERT INTO standing_rules in the gateway's features/docs/store.rs",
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

/// Where `identity::block` may be called: the turn alone (specs/114,
/// ADR 0109), which hands the eval what it says. An agent's name is
/// free text that repeats across owners (ADR 0073), so nothing could
/// key by it; only its id, a UUID, keys.
const BLOCK_CALLERS: &[(&str, &[&str])] = &[("sesh-gateway", &["core/runs/turn/"])];

/// What only a turn does (specs/114 FR-017, ADR 0109), each with the
/// gateway's modules that may name it: the turn itself, and where the
/// thing is defined or has another, different use. A chat, a background
/// run and the test stack's chat differ only in what they hand the turn.
const TURN_ONLY: &[(&str, &[&str])] = &[
    // What the gateway says first: who is talking, the features'
    // context, the news. (A tool's result carries its own notices: the
    // kernel's and the agent surface's.)
    ("identity::block(", &["core/runs/turn/"]),
    (".before_turn(", &["core/runs/turn/", "core/hooks.rs"]),
    (
        ".notices(",
        &[
            "core/runs/turn/",
            "core/kernel/mod.rs",
            "core/agents/mcp.rs",
        ],
    ),
    ("notices_block(", &["core/runs/turn/", "core/effects.rs"]),
    // Asking a runtime, and reading what it says: the seam's, called
    // by the turn (and passed on by the test stack's hand-over).
    (
        ".turn(",
        &[
            "core/runs/turn/",
            "core/runs/handed.rs",
            "core/seams/runtime/",
        ],
    ),
    ("reply::events(", &["core/seams/runtime/"]),
    ("reply::whole(", &["core/seams/runtime/"]),
    ("reduce_object(", &["core/seams/runtime/"]),
    // The link check on a reply.
    ("links::pages", &["core/runs/turn/", "core/links/"]),
    ("write_pieces(", &["core/runs/turn/", "core/links/"]),
    // The steps after a turn.
    (".after_turn(", &["core/runs/turn/", "core/hooks.rs"]),
    // A run's end, and what it read forgotten.
    ("UPDATE runs SET state = 'ended'", &["core/runs/ending.rs"]),
    ("reads.forget(", &["core/runs/ending.rs"]),
];

/// Each of [`TURN_ONLY`] named outside its modules, in the gateway.
fn turns_elsewhere(srcs: &Sources) -> Vec<String> {
    let mut out = vec![];
    for (what, may) in TURN_ONLY {
        for (file, code) in srcs {
            if without_comments(code).contains(what) && !allowed(file, may) {
                out.push(format!("{what} in the gateway's {file}"));
            }
        }
    }
    out
}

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
                    out.push(format!("{w} in {}", place(krate, file)));
                }
            }
        }
    }
    out
}

/// What makes a card open an outside address, and the only modules that
/// may name it: the card model and the core's own cards (specs/090 FR-008;
/// specs/096 FR-006, ADR 0092 d5). A feature's card may draw
/// `Target::Out` only for a button its declaration lists in `outs`,
/// whose address the core opens only under the button's origins (ADR
/// 0096; the conformance walk checks the declaration): `directions`'
/// card alone does. No feature opens one itself (`Acted::Out`) or opens
/// a page beside the card (`Target::Beside`).
const OUTSIDE_OPENERS: &[&str] = &["Acted::Out", "Target::Out", "Target::Beside"];
const OUTSIDE_OPENER_MODULES: &[(&str, &[&str])] =
    &[("sesh-gateway", &["core/cards/", "core/testing/world.rs"])];
/// The feature cards that draw `Target::Out` (ADR 0096), and nothing else.
const OUTSIDE_BUTTON_MODULES: &[(&str, &[&str])] = &[(
    "sesh-gateway",
    &[
        "core/cards/",
        "core/testing/world.rs",
        "features/directions/cards.rs",
    ],
)];

#[test]
fn only_the_core_opens_an_outside_address_from_a_card() {
    let all = [("sesh-gateway", sources("sesh-gateway"))];
    let mut found = stray_uses(
        &["Acted::Out", "Target::Beside"],
        OUTSIDE_OPENER_MODULES,
        &all,
    );
    found.extend(stray_uses(&["Target::Out"], OUTSIDE_BUTTON_MODULES, &all));
    assert!(found.is_empty(), "outside addresses opened: {found:#?}");
    // The core's two: an outside link's page and the connect card.
    // Sorted: the files come in the directory's order, which differs
    // from one machine to another.
    let mut users: Vec<&str> = all[0]
        .1
        .iter()
        .filter(|(f, code)| {
            f.starts_with("core/cards/") && !f.contains("/model/") && code.contains("Acted::Out")
        })
        .map(|(f, _)| f.as_str())
        .filter(|f| !matches!(*f, "core/cards/mod.rs" | "core/cards/routes.rs"))
        .collect();
    users.sort_unstable();
    assert_eq!(users, ["core/cards/connect.rs", "core/cards/link.rs"]);

    // The check fails on a planted violation.
    let planted = [(
        "sesh-gateway",
        vec![
            (
                "features/news/cards.rs".to_string(),
                "target: Target::Beside,".to_string(),
            ),
            (
                "core/cards/link.rs".to_string(),
                "Ok(Acted::Out(address))".to_string(),
            ),
        ],
    )];
    assert_eq!(
        stray_uses(OUTSIDE_OPENERS, OUTSIDE_OPENER_MODULES, &planted),
        vec!["Target::Beside in the gateway's features/news/cards.rs"]
    );
}

#[test]
fn the_identity_block_comes_only_from_its_inputs_and_its_callers() {
    // L-UNT-009: principle VI (specs/024 FR-003, FR-008, ADR 0031).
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

    // Each check fails on a planted violation.
    let planted = [(
        "sesh-gateway",
        vec![
            (
                "features/memory/actions.rs".to_string(),
                "let b = sesh_core::identity::block(&a, &u, now, None, Kind::Chat);".to_string(),
            ),
            (
                "core/runs/turn/mod.rs".to_string(),
                "identity::block(a, u, t, z, k)".to_string(),
            ),
        ],
    )];
    assert_eq!(
        stray_uses(&calls, BLOCK_CALLERS, &planted),
        vec!["identity::block( in the gateway's features/memory/actions.rs"]
    );
}

#[test]
fn a_turn_is_put_together_in_one_place() {
    // specs/114 FR-001, FR-017 (ADR 0109): the prompt, the runtime's
    // reply, its links, the steps after it and the run's end each have
    // one place, so a chat, a background run and the eval's chat can't
    // come to differ.
    let gateway = sources("sesh-gateway");
    let found = turns_elsewhere(&gateway);
    assert!(
        found.is_empty(),
        "a turn's steps outside the turn: {found:#?}"
    );
    // The turn and the ending are there to be the one place.
    for file in ["core/runs/turn/mod.rs", "core/runs/ending.rs"] {
        assert!(gateway.iter().any(|(f, _)| f == file), "no {file}");
    }
    // The eval's harness builds no opening of its own: it is handed the
    // gateway's.
    let cli = sources("sesh-cli");
    for (file, code) in &cli {
        let code = without_comments(code);
        for what in ["identity::block(", "notices_block("] {
            assert!(!code.contains(what), "{what} in sesh-cli/src/{file}");
        }
    }

    // Each rule fails on a planted violation, and only outside its
    // modules.
    let line = |what: &str| format!("    let x = k{what}a, b).await;\n");
    for (what, may) in TURN_ONLY {
        let mut planted: Sources = vec![
            ("core/relay/mod.rs".to_string(), line(what)),
            ("core/runs/scheduler.rs".to_string(), line(what)),
            ("core/commands.rs".to_string(), line(what)),
            ("features/job/actions.rs".to_string(), line(what)),
            // A comment may name what the code may not.
            ("core/ports.rs".to_string(), format!("// {}", line(what))),
        ];
        planted.extend(
            may.iter()
                .map(|m| (format!("{}x.rs", m.trim_end_matches("x.rs")), line(what)))
                .filter(|(f, _)| allowed(f, may)),
        );
        assert_eq!(
            turns_elsewhere(&planted),
            [
                "core/relay/mod.rs",
                "core/runs/scheduler.rs",
                "core/commands.rs",
                "features/job/actions.rs"
            ]
            .map(|f| format!("{what} in the gateway's {f}")),
            "{what}"
        );
    }
}

/// What only the places do (specs/117 FR-001, FR-002; ADR 0111 d1), each
/// with the gateway's modules that may name it: taking the agent's lock,
/// and writing a run's row as running. The chat relay, the test stack's
/// chat route and the scheduler ask `core/runs/slot.rs`.
const PLACE_ONLY: &[(&str, &[&str])] = &[
    ("lock_agent(", &["core/runs/slot.rs"]),
    ("state: \"running\",", &["core/runs/slot.rs"]),
    ("UPDATE runs SET state = 'running'", &["core/runs/slot.rs"]),
];

/// What kept its own note of which agent is running, or carried "make
/// way" beside the places: gone, and not to come back by name.
const PLACE_GONE: &[&str] = &[
    "turn_lock",
    "way_for(",
    "make_way(",
    "busy_background(",
    "fn busy(",
];

/// Each of [`PLACE_ONLY`] named outside its module, and each of
/// [`PLACE_GONE`] named anywhere, in the gateway.
fn places_elsewhere(srcs: &Sources) -> Vec<String> {
    let mut out = vec![];
    for (file, code) in srcs {
        let code = without_comments(code);
        for (what, may) in PLACE_ONLY {
            if code.contains(what) && !allowed(file, may) {
                out.push(format!("{what} in sesh-gateway/src/{file}"));
            }
        }
        for what in PLACE_GONE {
            if code.contains(what) {
                out.push(format!("{what} in sesh-gateway/src/{file}"));
            }
        }
    }
    out
}

#[test]
fn an_agents_place_in_a_run_is_decided_in_one_place() {
    // specs/117 FR-001, FR-002 (ADR 0111 d1): the stored runs under the
    // agent's lock are the only truth, read and written by one module.
    let gateway = sources("sesh-gateway");
    let found = places_elsewhere(&gateway);
    assert!(
        found.is_empty(),
        "an agent's place decided outside the places: {found:#?}"
    );
    assert!(
        gateway.iter().any(|(f, _)| f == "core/runs/slot.rs"),
        "no core/runs/slot.rs"
    );

    // Each rule fails on a planted violation, and only outside the
    // places' own module.
    let planted = |line: &str| -> Sources {
        vec![
            ("core/relay/mod.rs".to_string(), line.to_string()),
            ("core/runs/scheduler.rs".to_string(), line.to_string()),
            ("core/runs/slot.rs".to_string(), line.to_string()),
            // A comment may name what the code may not.
            ("core/ports.rs".to_string(), format!("// {line}")),
        ]
    };
    for (what, _) in PLACE_ONLY {
        assert_eq!(
            places_elsewhere(&planted(&format!("    let x = {what} y);\n"))),
            ["core/relay/mod.rs", "core/runs/scheduler.rs"]
                .map(|f| format!("{what} in sesh-gateway/src/{f}")),
            "{what}"
        );
    }
    for what in PLACE_GONE {
        assert_eq!(
            places_elsewhere(&planted(&format!("    let x = {what} y);\n"))),
            [
                "core/relay/mod.rs",
                "core/runs/scheduler.rs",
                "core/runs/slot.rs"
            ]
            .map(|f| format!("{what} in sesh-gateway/src/{f}")),
            "{what}"
        );
    }
}

/// The gate's own steps (specs/117 FR-017; ADR 0111 d10): private to
/// `core/agents/observe.rs`, where `Kernel::gated` alone calls them.
const GATE_STEPS: &[&str] = &[
    "fn reserve(",
    "fn settle(",
    "fn gate_before(",
    "fn gate_after(",
    "fn shut_line(",
];

/// What no other module may name: a call around the gate's one call.
const GATE_ONLY: &[&str] = &[
    "gate_before(",
    "gate_after(",
    "shut_line(",
    "observe::reserve",
    "observe::settle",
];

/// What is wrong with the gate: a step of it that another module could
/// call, no one call, or a step named outside its module.
fn gate_wrong(srcs: &Sources) -> Vec<String> {
    let mut out = vec![];
    for (file, code) in srcs {
        let code = without_comments(code);
        if file == "core/agents/observe.rs" {
            for step in GATE_STEPS {
                for line in code.lines().filter(|l| l.contains(step)) {
                    if line.trim_start().starts_with("pub") {
                        out.push(format!("{step} is not private to the gate"));
                    }
                }
                if !code.contains(step) {
                    out.push(format!("no {step} in the gate"));
                }
            }
            if !code.contains("fn gated") {
                out.push("no fn gated in the gate".to_string());
            }
            continue;
        }
        for what in GATE_ONLY {
            if code.contains(what) {
                out.push(format!("{what} in sesh-gateway/src/{file}"));
            }
        }
    }
    out
}

#[test]
fn every_tool_result_passes_one_gate_call() {
    // specs/117 FR-017 to FR-019 (ADR 0111 d10; ADR 0089 d1): a call's
    // place, its label and its lines are one call's, for every caller.
    let gateway = sources("sesh-gateway");
    let found = gate_wrong(&gateway);
    assert!(found.is_empty(), "{found:#?}");

    // It fails on each planted case.
    let gate: String = GATE_STEPS
        .iter()
        .map(|s| format!("    async {s}) {{}}\n"))
        .collect::<String>()
        + "    pub(in crate::core) async fn gated() {}\n";
    let planted = |gate: &str, other: &str| -> Sources {
        vec![
            ("core/agents/observe.rs".to_string(), gate.to_string()),
            ("core/agents/mcp.rs".to_string(), other.to_string()),
        ]
    };
    assert_eq!(gate_wrong(&planted(&gate, "")), Vec::<String>::new());
    for step in GATE_STEPS {
        let public = gate.replace(
            &format!("    async {step}"),
            &format!("    pub(in crate::core) async {step}"),
        );
        assert_eq!(
            gate_wrong(&planted(&public, "")),
            [format!("{step} is not private to the gate")],
            "{step}"
        );
        let gone = gate.replace(&format!("    async {step}) {{}}\n"), "");
        assert_eq!(
            gate_wrong(&planted(&gone, "")),
            [format!("no {step} in the gate")],
            "{step}"
        );
    }
    assert_eq!(
        gate_wrong(&planted(&gate.replace("fn gated", "fn other"), "")),
        ["no fn gated in the gate"]
    );
    for what in GATE_ONLY {
        assert_eq!(
            gate_wrong(&planted(&gate, &format!("    let x = k.{what} y);\n"))),
            [format!("{what} in sesh-gateway/src/core/agents/mcp.rs")],
            "{what}"
        );
        // A comment may name what the code may not.
        assert_eq!(
            gate_wrong(&planted(&gate, &format!("    // {what}\n"))),
            Vec::<String>::new()
        );
    }
}

/// The modules whose waits are woken (specs/117 FR-020 to FR-023): a
/// chat's wait for its agent, background model work's wait for the
/// chats, the relay's and the ask watcher's wait for something delivered.
const WOKEN: &[&str] = &[
    "core/relay/mod.rs",
    "core/channel.rs",
    "core/agents/mcp.rs",
    "core/runs/slot.rs",
];

/// What is wrong with the woken waits: a timer counted in milliseconds,
/// a sleep that is not the slow look, or a slow look under two seconds.
fn waits_wrong(srcs: &Sources) -> Vec<String> {
    let mut out = vec![];
    for (file, code) in srcs {
        if !WOKEN.contains(&file.as_str()) {
            continue;
        }
        let code = without_comments(code);
        if code.contains("from_millis(") {
            out.push(format!("from_millis( in sesh-gateway/src/{file}"));
        }
        for line in code.lines().filter(|l| l.contains("time::sleep(")) {
            if !line.contains("look") {
                out.push(format!(
                    "a sleep that is not the slow look in sesh-gateway/src/{file}"
                ));
            }
        }
        if file == "core/runs/slot.rs" {
            let secs = code
                .split("pub const LOOK_AGAIN: Duration = Duration::from_secs(")
                .nth(1)
                .and_then(|r| r.split(')').next())
                .and_then(|n| n.trim().parse::<u64>().ok());
            if !secs.is_some_and(|s| s >= 2) {
                out.push(format!("LOOK_AGAIN is {secs:?} seconds, not two or more"));
            }
        }
    }
    out
}

#[test]
fn a_wait_is_woken_and_looks_again_slowly() {
    // specs/117 FR-020 to FR-023, SC-003 (ADR 0111 d3, d4): nothing in
    // these modules polls; each wait is woken, and looks again on its own
    // only as a guard, no more often than every two seconds.
    let gateway = sources("sesh-gateway");
    for file in WOKEN {
        assert!(gateway.iter().any(|(f, _)| f == file), "no {file}");
    }
    let found = waits_wrong(&gateway);
    assert!(found.is_empty(), "{found:#?}");
    // The kernel's setting for the look is the constant, by default.
    let (_, kernel) = gateway
        .iter()
        .find(|(f, _)| f == "core/kernel/mod.rs")
        .expect("core/kernel/mod.rs");
    assert!(
        without_comments(kernel).contains("look_again: super::runs::slot::LOOK_AGAIN"),
        "Settings::look_again is not LOOK_AGAIN by default"
    );

    // It fails on each planted case, and only in these modules.
    let slot = "pub const LOOK_AGAIN: Duration = Duration::from_secs(2);\n";
    let planted = |file: &str, line: &str| -> Sources {
        vec![
            ("core/runs/slot.rs".to_string(), slot.to_string()),
            (file.to_string(), line.to_string()),
            // Another module's timers are its own.
            ("core/sessions.rs".to_string(), line.to_string()),
        ]
    };
    assert_eq!(
        waits_wrong(&planted("core/relay/mod.rs", "")),
        Vec::<String>::new()
    );
    assert_eq!(
        waits_wrong(&planted(
            "core/relay/mod.rs",
            "    () = tokio::time::sleep(k.settings.look_again) => None,\n"
        )),
        Vec::<String>::new()
    );
    for file in ["core/relay/mod.rs", "core/channel.rs", "core/agents/mcp.rs"] {
        assert_eq!(
            waits_wrong(&planted(
                file,
                "    let every = Duration::from_millis(500);\n"
            )),
            [format!("from_millis( in sesh-gateway/src/{file}")]
        );
        assert_eq!(
            waits_wrong(&planted(
                file,
                "    tokio::time::sleep(Duration::from_secs(1)).await;\n"
            )),
            [format!(
                "a sleep that is not the slow look in sesh-gateway/src/{file}"
            )]
        );
        // A comment may name what the code may not.
        assert_eq!(
            waits_wrong(&planted(file, "    // from_millis(500)\n")),
            Vec::<String>::new()
        );
    }
    let fast: Sources = vec![(
        "core/runs/slot.rs".to_string(),
        slot.replace("from_secs(2)", "from_secs(1)"),
    )];
    assert_eq!(
        waits_wrong(&fast),
        ["LOOK_AGAIN is Some(1) seconds, not two or more"]
    );
    let gone: Sources = vec![("core/runs/slot.rs".to_string(), String::new())];
    assert_eq!(
        waits_wrong(&gone),
        ["LOOK_AGAIN is None seconds, not two or more"]
    );
}

/// What the scheduler's second way to make a pass was made of, and its
/// own note of which agent had a run: gone from `core/runs/scheduler.rs`
/// (specs/117 FR-024; ADR 0111 d9).
const PASS_GONE: &[&str] = &["fn tick", "going", "give_back", "is_going"];

/// What is wrong with the scheduler's source: more or fewer than one
/// call of `due_now(` (its definition aside), or one of [`PASS_GONE`].
fn passes_wrong(code: &str) -> Vec<String> {
    let code = without_comments(code);
    let calls = code.matches("due_now(").count() - code.matches("fn due_now(").count();
    let mut out = vec![];
    if calls != 1 {
        out.push(format!("due_now( is called {calls} times"));
    }
    for what in PASS_GONE {
        if code.contains(what) {
            out.push(format!("{what} in the scheduler"));
        }
    }
    out
}

#[test]
fn the_scheduler_has_one_pass() {
    // specs/117 FR-024 (ADR 0111 d9): what is due is picked and started
    // by one function, which the gateway's loop and every test drive.
    let gateway = sources("sesh-gateway");
    let (_, scheduler) = gateway
        .iter()
        .find(|(f, _)| f == "core/runs/scheduler.rs")
        .expect("core/runs/scheduler.rs");
    let found = passes_wrong(scheduler);
    assert!(found.is_empty(), "{found:#?}");

    // It fails on each planted case.
    let one = "async fn due_now(&self) {}\nasync fn pass(&self) { self.due_now().await; }\n";
    assert_eq!(passes_wrong(one), Vec::<String>::new());
    assert_eq!(
        passes_wrong(&format!(
            "{one}async fn other(&self) {{ self.due_now().await; }}\n"
        )),
        ["due_now( is called 2 times"]
    );
    assert_eq!(
        passes_wrong("async fn due_now(&self) {}\n"),
        ["due_now( is called 0 times"]
    );
    for what in PASS_GONE {
        assert!(
            passes_wrong(&format!("{one}    let x = {what};\n"))
                .contains(&format!("{what} in the scheduler")),
            "{what}"
        );
        // A comment may name what the code may not.
        assert_eq!(
            passes_wrong(&format!("{one}// {what}\n")),
            Vec::<String>::new()
        );
    }
}

/// What gave a feature a way to any host (specs/118, ADR 0112): a kind
/// of outside service beside "one component at one address". Gone from
/// the gateway's code.
const REACH_GONE: &[&str] = &["Hosts::", "enum Hosts"];

/// A request by a whole address, which the core's handle no longer
/// takes: a feature asks by component and path (`call`).
const WHOLE_ADDRESS: &[&str] = &["pub async fn get(", "pub async fn send("];

/// What `schedule` would need to reach anything outside sesh, or a
/// model: a declared reach, or one of the handles that needs one.
const SCHEDULE_REACH: &[&str] = &[
    "reaches:",
    "Reaches",
    "cx.outside",
    "cx.mcp",
    "cx.rest",
    "cx.session",
    "cx.secrets",
    "cx.grant",
    "cx.model",
];

/// Where the gateway's code can reach more than a service at one
/// address: a kind of host anywhere, a request by a whole address in
/// the core's handle, or any reach in `schedule`.
fn reach_breaks(srcs: &Sources) -> Vec<String> {
    let mut out = vec![];
    for (file, code) in srcs {
        let code = without_comments(code);
        for what in REACH_GONE {
            if code.contains(what) {
                out.push(format!("{what} in the gateway's {file}"));
            }
        }
        if file == "core/outside.rs" {
            for what in WHOLE_ADDRESS {
                if code.contains(what) {
                    out.push(format!("{what} in the gateway's {file}"));
                }
            }
        }
        if file.starts_with("features/schedule/") {
            for what in SCHEDULE_REACH {
                if code.contains(what) {
                    out.push(format!("{what} in the gateway's {file}"));
                }
            }
        }
    }
    out
}

#[test]
fn a_feature_reaches_only_services_at_one_address() {
    // specs/118 FR-004, FR-005, FR-013, SC-001 (ADR 0112): an outside
    // service is one component at one address, the core takes no whole
    // address from a feature, and `schedule` reaches nothing. So the
    // gateway cannot be made to ask a page an agent named.
    let gateway = sources("sesh-gateway");
    let found = reach_breaks(&gateway);
    assert!(found.is_empty(), "{found:#?}");
    // What it is in place of: a service's one address, and the one way
    // to ask.
    let file = |name: &str| &gateway.iter().find(|(f, _)| f == name).expect(name).1;
    assert!(file("core/declare.rs").contains("pub at: &'static str,"));
    assert!(file("core/outside.rs").contains("pub async fn call("));

    // It fails on each planted case.
    let planted =
        |file: &str, code: &str| reach_breaks(&vec![(file.to_string(), code.to_string())]);
    for what in REACH_GONE {
        for file in ["core/declare.rs", "features/news/client.rs"] {
            assert_eq!(
                planted(file, &format!("x {what} y")),
                [format!("{what} in the gateway's {file}")]
            );
        }
    }
    for what in WHOLE_ADDRESS {
        assert_eq!(
            planted("core/outside.rs", &format!("{what}&self, url: &str)")),
            [format!("{what} in the gateway's core/outside.rs")]
        );
        // Another module's function of that name is not the handle's.
        assert_eq!(planted("core/egress.rs", what), Vec::<String>::new());
    }
    for what in SCHEDULE_REACH {
        assert!(
            planted("features/schedule/source.rs", &format!("x {what} y")).contains(&format!(
                "{what} in the gateway's features/schedule/source.rs"
            )),
            "{what}"
        );
        // Another feature may reach what it declares.
        assert_eq!(
            planted("features/news/client.rs", &format!("x {what} y")),
            Vec::<String>::new()
        );
    }
    // A comment may name what the code may not.
    assert_eq!(
        planted("features/schedule/lib.rs", "// cx.outside, Hosts::Public"),
        Vec::<String>::new()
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
    // The stub finds the context the gateway adds before a turn by it.
    let stub = std::fs::read_to_string(root.join("crates/sesh-stub-llm/src/main.rs")).unwrap();
    let prefix = stub
        .split("const CONTEXT_HEADER: &str = \"")
        .nth(1)
        .and_then(|r| r.split('"').next())
        .expect("the stub's CONTEXT_HEADER");
    assert!(
        prefix.len() > 20 && sesh_core::CONTEXT_HEADER.starts_with(prefix),
        "the stub looks for {prefix:?}"
    );
}

#[test]
fn the_notices_heading_is_one_text_everywhere() {
    // specs/121 FR-007: the gateway writes its notices under it, and the
    // runtime finds that block by it, to move it out of the system text
    // and into the latest message.
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("..").join("..");
    let context = std::fs::read_to_string(root.join("runtime/src/context.js")).unwrap();
    assert!(
        context.contains(&format!(
            "NOTICES_HEADER = \"{}\"",
            sesh_core::NOTICES_HEADER
        )),
        "runtime/src/context.js's NOTICES_HEADER is not sesh_core::NOTICES_HEADER"
    );
    // The stub reads the person's words after the notices by it.
    let stub = std::fs::read_to_string(root.join("crates/sesh-stub-llm/src/main.rs")).unwrap();
    let prefix = stub
        .split("const NOTICES_HEADER: &str = \"")
        .nth(1)
        .and_then(|r| r.split('"').next())
        .expect("the stub's NOTICES_HEADER");
    assert!(
        prefix.len() > 10 && sesh_core::NOTICES_HEADER.starts_with(prefix),
        "the stub looks for {prefix:?}"
    );
}

#[test]
fn the_time_lines_prefix_is_one_text_everywhere() {
    // specs/104 FR-007: the gateway sends the time apart from its identity
    // block, and the runtime finds that line by how it starts.
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("..").join("..");
    let context = std::fs::read_to_string(root.join("runtime/src/context.js")).unwrap();
    assert!(
        context.contains(&format!("NOW_PREFIX = \"{}\"", sesh_core::NOW_PREFIX)),
        "runtime/src/context.js's NOW_PREFIX is not sesh_core::NOW_PREFIX"
    );
}

// ---------------------------------------------------------------------------
// One place each (specs/112, ADR 0107)

/// A crate's sources up to each file's tests module (`#[cfg(test)]` on a
/// `mod`), where [`sources`] stops at the first test-only item: a file
/// with one such item part-way keeps the code after it.
fn sources_to_tests(krate: &str) -> Sources {
    read_sources(krate, |text| {
        let end = text.rfind("#[cfg(test)]\nmod ").unwrap_or(text.len());
        text[..end].to_string()
    })
}

/// `code` with no comments and no whitespace, so a statement reads the
/// same however it is wrapped.
fn squeezed(code: &str) -> String {
    without_comments(code)
        .chars()
        .filter(|c| !c.is_whitespace())
        .collect()
}

/// Audit writes whose failure is thrown away (specs/112 FR-020): a
/// statement that writes a row and discards the result, by `let _ =` or
/// by `.ok()`. A row nothing waits on goes through `Audit::note`, which
/// counts and logs a loss; a step that changes something goes through
/// `Audit::step`. The audit module itself is where both are made.
fn discarded_audit_writes(srcs: &Sources) -> Vec<String> {
    let mut out = vec![];
    for (file, code) in srcs {
        if file == "core/audit.rs" {
            continue;
        }
        let flat = squeezed(code);
        for stmt in flat.split(';') {
            let writes = stmt.contains("audit.write(") || stmt.contains("audit().write(");
            if !writes {
                continue;
            }
            // The statement's own start: after the last block opened or
            // closed before the write.
            let at = stmt.find("audit").unwrap_or(0);
            let start = stmt[..at].rfind(['{', '}']).map_or(0, |i| i + 1);
            let own = &stmt[start..];
            if own.starts_with("let_=") || own.ends_with(".ok()") {
                out.push(format!("a discarded audit write in {file}"));
            }
        }
    }
    out
}

#[test]
fn no_audit_write_is_discarded() {
    let found = discarded_audit_writes(&sources_to_tests("sesh-gateway"));
    assert!(found.is_empty(), "{found:#?}");

    // The check fails on a planted violation, on one line or wrapped,
    // and passes a write that is handled.
    let planted: Sources = vec![
        (
            "core/ports.rs".into(),
            "fn f() { if bad { let _ = k.audit.write(&e).await; } }".into(),
        ),
        (
            "core/agents/auth.rs".into(),
            "let _ = s\n    .kernel\n    .audit\n    .write(&failed_row(&src, None, why))\n    .await;"
                .into(),
        ),
        (
            "core/hooks.rs".into(),
            "self.audit.write(&e).await.ok();".into(),
        ),
        (
            "core/notify.rs".into(),
            "if self.audit.write(&e).await.is_err() { return Err(down()); }\n\
             self.audit.note(&e).await;\n\
             // let _ = self.audit.write(&e).await;"
                .into(),
        ),
    ];
    assert_eq!(
        discarded_audit_writes(&planted),
        vec![
            "a discarded audit write in core/ports.rs",
            "a discarded audit write in core/agents/auth.rs",
            "a discarded audit write in core/hooks.rs",
        ]
    );
}

/// Where a feature's context may be built (specs/112 FR-015): its own
/// module, which holds `Kernel::with_cx` and `Within`.
const CONTEXT_MODULES: &[(&str, &[&str])] = &[("sesh-gateway", &["core/cx.rs"])];

#[test]
fn a_features_context_is_opened_in_one_place() {
    let all = [("sesh-gateway", sources_to_tests("sesh-gateway"))];
    let found = stray_uses(&["Cx::new("], CONTEXT_MODULES, &all);
    assert!(found.is_empty(), "a context built by hand: {found:#?}");
    // The one opener is there, and is what the kernel's action path uses.
    let cx = &all[0].1.iter().find(|(f, _)| f == "core/cx.rs").unwrap().1;
    assert!(cx.contains("async fn with_cx<"));
    assert_eq!(
        cx.matches("Cx::new(").count(),
        3,
        "with_cx and Within's two"
    );

    // The check fails on a planted violation.
    let planted = [(
        "sesh-gateway",
        vec![
            (
                "core/known.rs".to_string(),
                "let mut cx = Cx::new(self, f, owner, &actor, tx.rows(), now, added);".to_string(),
            ),
            (
                "core/cx.rs".to_string(),
                "let mut cx = Cx::new(self, open.feature, open.owner);".to_string(),
            ),
        ],
    )];
    assert_eq!(
        stray_uses(&["Cx::new("], CONTEXT_MODULES, &planted),
        vec!["Cx::new( in the gateway's core/known.rs"]
    );
}

/// Where a person's folder is named and opened (specs/119 FR-002,
/// ADR 0113): the folder store builds every path under the folders root
/// and opens every file there. The program says where the root is; the
/// kernel only holds the store it was given. A feature reaches a folder
/// through `cx.folder()` and touches no disk of its own.
const FOLDER_ROOT: &[&str] = &["Folders::at(", "SESH_FOLDERS_DIR"];
const FOLDER_ROOT_MODULES: &[(&str, &[&str])] = &[("sesh-gateway", &["core/folders/", "main.rs"])];
const FOLDER_STORE: &[&str] = &["seams.folders", "folders::changes::", "folders::git::"];
const FOLDER_STORE_MODULES: &[(&str, &[&str])] = &[("sesh-gateway", &["core/folders/"])];
/// What opens a file: no feature names any of it.
const DISK: &[&str] = &[
    "std::fs",
    "tokio::fs",
    "std::path",
    "File::open",
    "File::create",
];

/// A feature's file that touches the disk itself.
fn features_on_disk(srcs: &Sources) -> Vec<String> {
    let mut out = vec![];
    for (file, code) in srcs {
        if !file.starts_with("features/") {
            continue;
        }
        for d in DISK {
            if code.contains(d) {
                out.push(format!("{d} in the gateway's {file}"));
            }
        }
    }
    out
}

#[test]
fn a_persons_folder_is_named_in_one_place() {
    let all = [("sesh-gateway", sources("sesh-gateway"))];
    let found = stray_uses(FOLDER_ROOT, FOLDER_ROOT_MODULES, &all);
    assert!(
        found.is_empty(),
        "the folders root named elsewhere: {found:#?}"
    );
    let found = stray_uses(FOLDER_STORE, FOLDER_STORE_MODULES, &all);
    assert!(
        found.is_empty(),
        "the folder store reached into: {found:#?}"
    );
    let found = features_on_disk(&all[0].1);
    assert!(found.is_empty(), "a feature on the disk: {found:#?}");
    // The store is there, names the directory by the owner's digest and
    // is the only user of the store the kernel holds.
    let store = &all[0].1.iter().find(|(f, _)| f == "core/folders/mod.rs");
    let store = &store.expect("the folder store").1;
    assert!(store.contains("owner_folder("));
    assert!(store.contains("seams.folders"));

    // The check fails on a planted violation.
    let planted = [(
        "sesh-gateway",
        vec![
            (
                "features/memory/store.rs".to_string(),
                "let text = std::fs::read_to_string(dir.join(\"MEMORY.md\"))?;".to_string(),
            ),
            (
                "core/blobs.rs".to_string(),
                "let dir = k.seams.folders.dir(owner);".to_string(),
            ),
            (
                "core/kernel/mod.rs".to_string(),
                "folders: Arc::new(Folders::at(\"/var/lib/sesh/folders\")),".to_string(),
            ),
            (
                "core/folders/mod.rs".to_string(),
                "let f = w.k.seams.folders.clone(); std::fs::read(path)".to_string(),
            ),
            (
                "main.rs".to_string(),
                "Folders::at(env(\"SESH_FOLDERS_DIR\"))".to_string(),
            ),
        ],
    )];
    assert_eq!(
        stray_uses(FOLDER_ROOT, FOLDER_ROOT_MODULES, &planted),
        vec!["Folders::at( in the gateway's core/kernel/mod.rs"]
    );
    assert_eq!(
        stray_uses(FOLDER_STORE, FOLDER_STORE_MODULES, &planted),
        vec!["seams.folders in the gateway's core/blobs.rs"]
    );
    assert_eq!(
        features_on_disk(&planted[0].1),
        vec!["std::fs in the gateway's features/memory/store.rs"]
    );
}

/// What reads a file's header (specs/119, data-model.md "A header"): its
/// fence as a string of its own or at a line's start, which only the one
/// reader names. A feature that parsed a header of its own would read a
/// hand-edited file differently from the rest of sesh.
const HEADER_FENCE: &[&str] = &["\"---\"", "\"---\\n"];
const HEADER_MODULES: &[(&str, &[&str])] = &[("sesh-gateway", &["core/folders/header.rs"])];

#[test]
fn a_header_is_read_in_one_place() {
    let all = [("sesh-gateway", sources("sesh-gateway"))];
    let found = stray_uses(HEADER_FENCE, HEADER_MODULES, &all);
    assert!(found.is_empty(), "a header read by hand: {found:#?}");
    let reader = &all[0].1.iter().find(|(f, _)| f == "core/folders/header.rs");
    let reader = &reader.expect("the header's reader").1;
    assert!(reader.contains("pub fn read(") && reader.contains("pub fn write("));

    // The check fails on a planted violation.
    let planted = [(
        "sesh-gateway",
        vec![
            (
                "features/schedule/file.rs".to_string(),
                "let rest = text.strip_prefix(\"---\\n\")?;".to_string(),
            ),
            (
                "core/folders/header.rs".to_string(),
                "const FENCE: &str = \"---\";".to_string(),
            ),
        ],
    )];
    assert_eq!(
        stray_uses(HEADER_FENCE, HEADER_MODULES, &planted),
        vec!["\"---\\n in the gateway's features/schedule/file.rs"]
    );
}

/// A state the core keeps under fixed words (specs/112 FR-004, FR-005):
/// its table, the columns that hold its words, the words, and the one
/// module that may compare or write them.
struct Stated {
    table: &'static str,
    columns: &'static [&'static str],
    words: &'static [&'static str],
    module: &'static str,
}

const STATES: &[Stated] = &[
    Stated {
        table: "asks",
        columns: &["state", "outcome"],
        words: &[
            "pending", "running", "done", "denied", "expired", "refused", "failed", "unknown",
            "waiting",
        ],
        module: "core/asks.rs",
    },
    Stated {
        table: "list_rows",
        columns: &["state"],
        words: &[
            "listed", "made", "skipped", "failed", "refused", "unticked", "declined", "expired",
        ],
        module: "core/lists.rs",
    },
    Stated {
        table: "confirmations",
        columns: &["status", "outcome"],
        words: &[
            "pending", "allowed", "denied", "expired", "done", "refused", "failed",
        ],
        module: "core/confirm.rs",
    },
    Stated {
        table: "operations",
        columns: &["state"],
        words: &["started", "done", "failed", "unknown"],
        module: "core/operations.rs",
    },
    // specs/119: where a change to a person's folder stands.
    Stated {
        table: "folder_changes",
        columns: &["state"],
        words: &["started", "settled", "failed"],
        module: "core/folders/changes.rs",
    },
];

/// The values a state's module reads a row into, by the field that
/// holds them: compared with a word outside the module, they are a
/// state's word in the wrong place.
const STATE_FIELDS: &[(&str, &str)] = &[
    ("ask.state", "core/asks.rs"),
    ("ask.outcome", "core/asks.rs"),
    ("earlier.state", "core/asks.rs"),
    ("row.state", "core/lists.rs"),
    ("c.status", "core/confirm.rs"),
    ("op.state", "core/operations.rs"),
];

/// A state's word compared or written outside its module: in a
/// statement of SQL that names the state's table and gives one of its
/// columns a quoted word, or in code that compares a state's field with
/// a string.
fn stray_state_words(srcs: &Sources) -> Vec<String> {
    let mut out = vec![];
    for (file, code) in srcs {
        let code = without_comments(code);
        // SQL: each string literal (a statement is one literal, wrapped
        // with `\` or `concat`-free in this crate).
        let flat: String = code.split_whitespace().collect::<Vec<_>>().join(" ");
        let flat = flat.replace("\\ ", "");
        for s in STATES {
            if file == s.module {
                continue;
            }
            for sql in flat.split('"').skip(1).step_by(2) {
                let names_table = [" ", "("].iter().any(|before| {
                    ["FROM", "UPDATE", "INTO", "JOIN"].iter().any(|verb| {
                        sql.contains(&format!("{verb} {}{before}", s.table))
                            || sql.ends_with(&format!("{verb} {}", s.table))
                    })
                });
                if !names_table {
                    continue;
                }
                for col in s.columns {
                    for w in s.words {
                        let hit = [
                            format!("{col} = '{w}'"),
                            format!("{col} <> '{w}'"),
                            format!("{col} != '{w}'"),
                        ]
                        .iter()
                        .any(|p| sql.contains(p.as_str()))
                            || sql.split(&format!("{col} IN (")).skip(1).any(|rest| {
                                rest.split(')')
                                    .next()
                                    .unwrap_or("")
                                    .contains(&format!("'{w}'"))
                            })
                            || sql.split(&format!("{col} NOT IN (")).skip(1).any(|rest| {
                                rest.split(')')
                                    .next()
                                    .unwrap_or("")
                                    .contains(&format!("'{w}'"))
                            });
                        if hit {
                            out.push(format!("{}.{col} '{w}' in SQL in {file}", s.table));
                        }
                    }
                }
            }
        }
        let tight = squeezed(&code);
        for (field, module) in STATE_FIELDS {
            if file == module {
                continue;
            }
            for op in [
                "==\"",
                "!=\"",
                ".as_str()==\"",
                ".as_str()!=\"",
                ".as_deref()==Some(\"",
            ] {
                if tight.contains(&format!("{field}{op}")) {
                    out.push(format!("{field} compared with a word in {file}"));
                }
            }
        }
    }
    out.sort();
    out.dedup();
    out
}

#[test]
fn a_states_words_live_in_its_module() {
    let found = stray_state_words(&sources_to_tests("sesh-gateway"));
    assert!(found.is_empty(), "{found:#?}");

    // The check fails on a planted violation, in code and in SQL, and
    // passes the module that owns the words and another table's column
    // of the same name.
    let planted: Sources = vec![
        (
            "core/cards/ask.rs".into(),
            "let pending = ask.state == \"pending\" && ask.expires_at > now;".into(),
        ),
        (
            "core/runs/mod.rs".into(),
            "rows.query(\"SELECT id FROM asks WHERE run = $1 \\\n     AND state = 'pending'\", &[&run])"
                .into(),
        ),
        (
            "core/kernel/lists.rs".into(),
            "rows.execute(\"UPDATE list_rows SET state = 'declined' WHERE ask = $1\", &[&id])"
                .into(),
        ),
        (
            "core/asks.rs".into(),
            "rows.execute(\"UPDATE asks SET state = 'expired' WHERE state = 'pending'\", &[])"
                .into(),
        ),
        (
            "core/runs/scheduler.rs".into(),
            "rows.query(\"SELECT id FROM runs WHERE state = 'running'\", &[])".into(),
        ),
    ];
    assert_eq!(
        stray_state_words(&planted),
        vec![
            "ask.state compared with a word in core/cards/ask.rs",
            "asks.state 'pending' in SQL in core/runs/mod.rs",
            "list_rows.state 'declined' in SQL in core/kernel/lists.rs",
        ]
    );
}

/// `code` without its comments: a line's `//` onwards (outside a string)
/// is dropped, so a document may name what the code may not.
fn without_comments(code: &str) -> String {
    let mut out = String::new();
    for line in code.lines() {
        let mut in_str = false;
        let mut prev = ' ';
        let mut cut = line.len();
        for (i, c) in line.char_indices() {
            if c == '"' && prev != '\\' {
                in_str = !in_str;
            }
            if !in_str && c == '/' && prev == '/' {
                cut = i - 1;
                break;
            }
            prev = c;
        }
        out.push_str(&line[..cut]);
        out.push('\n');
    }
    out
}

/// The gateway's features, by their folders under `features/`.
fn feature_ids(srcs: &Sources) -> Vec<String> {
    let mut ids: Vec<String> = srcs
        .iter()
        .filter_map(|(f, _)| f.strip_prefix("features/")?.split_once('/'))
        .map(|(id, _)| id.to_string())
        .collect();
    ids.sort();
    ids.dedup();
    ids
}

/// Strings of the core's that are also a feature's id, where they are not
/// the feature:
///
/// - the chat app's own words: its API names a message's attached files
///   `files` (contracts/app-api.md §4), in the relay's chats;
/// - the icon font's own name for an icon (`schedule`, a clock;
///   `directions`, a road sign).
///
/// Each may appear, as a string only, in the files listed. What starts a
/// run is no longer among them: a run's kind is the feature that started
/// it, and the core holds neither `schedule` nor `job` (specs/113, ADR
/// 0108).
const CHAT_APP_WORDS: &[(&str, &[&str])] = &[
    ("\"files\"", &["core/relay/chats.rs"]),
    ("\"schedule\"", &["core/cards/model/icon.rs"]),
    ("\"directions\"", &["core/cards/model/icon.rs"]),
];

/// Every break of the gateway's layers (ADR 0043 d1, d17):
///
/// - a file under `core/` that names a feature: the `features` module, a
///   feature's folder, or a feature's id as a module, a string or a
///   query's literal (`'job'`);
/// - a file under `features/<a>/` that names `features/<b>/`;
/// - a file outside `core/data.rs` that connects to Postgres;
/// - a file outside `core/audit.rs` that writes the audit log.
///
/// A string in `CHAT_APP_WORDS` is not the feature's, in the files it lists.
fn layer_breaks(srcs: &Sources) -> Vec<String> {
    let ids = feature_ids(srcs);
    let mut out = vec![];
    for (file, code) in srcs {
        let code = without_comments(code);
        if file.starts_with("core/") {
            let mut names: Vec<String> = vec!["features::".into(), "features/".into()];
            for id in &ids {
                names.push(format!("{id}::"));
                names.push(format!("\"{id}\""));
                names.push(format!("'{id}'"));
            }
            for n in &names {
                let theirs = CHAT_APP_WORDS
                    .iter()
                    .any(|(w, files)| w == n && files.contains(&file.as_str()));
                if code.contains(n.as_str()) && !theirs {
                    out.push(format!("core names a feature ({n}) in {file}"));
                }
            }
        }
        if let Some((mine, _)) = file
            .strip_prefix("features/")
            .and_then(|r| r.split_once('/'))
        {
            for other in ids.iter().filter(|id| *id != mine) {
                for n in [
                    // Another feature's crate (specs/116): the compiler
                    // refuses it too, while the manifests say so.
                    format!("sesh_feature_{other}"),
                    format!("features::{other}"),
                    format!("super::super::{other}"),
                    format!("features/{other}/"),
                ] {
                    if code.contains(&n) {
                        out.push(format!("features/{mine} names features/{other} in {file}"));
                    }
                }
            }
        }
        for m in ["tokio_postgres::connect", "tokio_postgres::Config", "NoTls"] {
            if code.contains(m) && file != "core/data.rs" {
                out.push(format!("a connection to Postgres ({m}) in {file}"));
            }
        }
        for m in [
            "INSERT INTO audit ",
            "INSERT INTO audit(",
            "UPDATE audit ",
            "DELETE FROM audit",
        ] {
            if code.contains(m) && file != "core/audit.rs" {
                out.push(format!("a write to the audit log ({}) in {file}", m.trim()));
            }
        }
    }
    out
}

#[test]
fn the_core_names_no_feature_and_a_feature_names_no_other() {
    // L-OTH-004 (the core names no feature; a feature reaches no other),
    // L-ISO-005 (the cli half: only the core connects to Postgres and
    // writes the audit log); ADR 0043 d1, d2, d17.
    let gw = sources("sesh-gateway");
    assert!(
        !feature_ids(&gw).is_empty(),
        "no feature under crates/features/"
    );
    let found = layer_breaks(&gw);
    assert!(found.is_empty(), "the gateway's layers: {found:#?}");

    // Each fails on a planted violation.
    let planted: Sources = vec![
        ("features/memory/lib.rs".into(), "pub static MEMORY".into()),
        ("features/news/lib.rs".into(), "pub static NEWS".into()),
        (
            "core/hooks.rs".into(),
            "// memory:: in a comment is fine\nlet m = &sesh_features::memory::MEMORY;".into(),
        ),
        (
            "core/index/mod.rs".into(),
            "if f.id == \"memory\" { return; }".into(),
        ),
        (
            "features/news/actions.rs".into(),
            "use sesh_feature_memory::store;".into(),
        ),
        (
            "features/news/cards.rs".into(),
            "include_str!(\"../../features/memory/schema.sql\")".into(),
        ),
        (
            "features/memory/store.rs".into(),
            "let (c, conn) = tokio_postgres::connect(url, NoTls).await?;".into(),
        ),
        (
            "core/kernel/mod.rs".into(),
            "rows.execute(\"INSERT INTO audit (actor) VALUES ('x')\", &[])".into(),
        ),
        ("features/files/lib.rs".into(), "pub static FILES".into()),
        // The chat app's own word, in its API: not the feature.
        ("core/relay/chats.rs".into(), "v[\"files\"] = items;".into()),
        ("core/effects.rs".into(), "if f.id == \"files\" {}".into()),
        // A run's kind is no word of the core's (specs/113): neither as a
        // string nor in a query.
        (
            "core/runs/mod.rs".into(),
            "\"news\" => Kind::News,\nrows.query(\"SELECT 1 FROM runs WHERE kind = 'news'\", &[])"
                .into(),
        ),
    ];
    assert_eq!(
        layer_breaks(&planted),
        vec![
            "core names a feature (features::) in core/hooks.rs",
            "core names a feature (memory::) in core/hooks.rs",
            "core names a feature (\"memory\") in core/index/mod.rs",
            "features/news names features/memory in features/news/actions.rs",
            "features/news names features/memory in features/news/cards.rs",
            "a connection to Postgres (tokio_postgres::connect) in features/memory/store.rs",
            "a connection to Postgres (NoTls) in features/memory/store.rs",
            "a write to the audit log (INSERT INTO audit) in core/kernel/mod.rs",
            "core names a feature (\"files\") in core/effects.rs",
            "core names a feature (\"news\") in core/runs/mod.rs",
            "core names a feature ('news') in core/runs/mod.rs",
        ]
    );
}

/// Where the CLI and the shared types may name a feature, as a string, and
/// why: everything else learns the features from the gateway image
/// (`sesh-gateway features`, ADR 0043 d10, d25), so adding one touches no
/// list here.
const CLI_NAMES_A_FEATURE: &[(&str, &[&str])] = &[
    // An agent granted the browser gets its session container (the
    // browser's image, network and profile volume), whose image the build
    // check covers (specs/125), and stub mode relaxes one of its settings.
    // The doctor's own-addresses (specs/082): the features that refuse
    // the home's own address where an agent names a public one.
    (
        "browser",
        &[
            "up/compose.rs",
            "up/mod.rs",
            "main.rs",
            "agent.rs",
            "build.rs",
            "doctor/own_addresses.rs",
        ],
    ),
    // Stub mode's relaxation of one of its settings (`TEST_RELAXATIONS`),
    // and the eval's same one, for its fake feeds' private address.
    (
        "news",
        &["up/compose.rs", "eval/mod.rs", "doctor/own_addresses.rs"],
    ),
    ("schedule", &["doctor/own_addresses.rs"]),
    // The eval follows a job from sitting to sitting (specs/093 FR-057,
    // ADR 0089 d12): its harness reads the job's rows and presses its
    // cards, as the suite's tasks name their features.
    ("job", &["eval/long.rs"]),
    // Stub mode's threshold for its stand-in models' scores; the bench
    // sees a told fact found by the library's search of the person's
    // memory, and sizes what memory keeps (specs/108 FR-052).
    ("memory", &["identity.rs", "up/compose.rs", "eval/bench.rs"]),
    // Other things by the same word: the backup's and `sesh up`'s `files`.
    ("files", &["backup.rs", "up/mod.rs"]),
];

/// Each feature id the CLI's or the shared types' code names as a string
/// where `CLI_NAMES_A_FEATURE` doesn't allow it. The eval's tasks (each
/// named for a feature, and checked against the gateway's list) and the
/// test fakes are left out.
fn cli_feature_names(ids: &[String], srcs: &[(&str, Sources)]) -> Vec<String> {
    let mut out = vec![];
    for (krate, files) in srcs {
        for (file, code) in files {
            // The suite's tasks are each a feature's (ADR 0043 d26).
            if file == "eval/suite.rs" || file == "host/fake.rs" {
                continue;
            }
            let code = without_comments(code);
            for id in ids {
                if !code.contains(&format!("\"{id}\"")) {
                    continue;
                }
                let allowed = CLI_NAMES_A_FEATURE
                    .iter()
                    .any(|(n, fs)| n == id && fs.contains(&file.as_str()));
                if !allowed {
                    out.push(format!("{krate} names the feature {id} in {file}"));
                }
            }
        }
    }
    out
}

#[test]
fn the_cli_learns_the_features_from_the_gateway() {
    // L-OPS-032, ADR 0043 d10, d25 (T031, T032): no list of features in
    // the CLI or the shared types.
    let ids = feature_ids(&sources("sesh-gateway"));
    let srcs = [
        ("sesh-cli", sources("sesh-cli")),
        ("sesh-core", sources("sesh-core")),
    ];
    let found = cli_feature_names(&ids, &srcs);
    assert!(found.is_empty(), "{found:#?}");
    // It fails on one planted.
    let planted = [(
        "sesh-cli",
        vec![(
            "agent.rs".to_string(),
            "const KNOWN: [&str; 2] = [\"memory\", \"news\"];".to_string(),
        )],
    )];
    assert_eq!(
        cli_feature_names(&ids, &planted),
        vec![
            "sesh-cli names the feature memory in agent.rs",
            "sesh-cli names the feature news in agent.rs",
        ]
    );
}

/// The Actions a workflow uses that are not pinned to a commit SHA
/// (specs/073 US6): a tag can be moved to other code, a SHA cannot.
fn unpinned_actions(file: &str, workflow: &str) -> Vec<String> {
    workflow
        .lines()
        .filter_map(|l| {
            let l = l.trim_start().trim_start_matches("- ").trim_start();
            let used = l.strip_prefix("uses:")?.trim();
            let used = used.split('#').next()?.trim();
            // A local action (`./…`) is this repository's own code.
            if used.starts_with("./") {
                return None;
            }
            let pinned = used
                .rsplit_once('@')
                .is_some_and(|(_, r)| r.len() == 40 && r.bytes().all(|b| b.is_ascii_hexdigit()));
            (!pinned).then(|| format!("{file} uses {used}"))
        })
        .collect()
}

#[test]
fn every_action_is_pinned_by_its_commit() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../.github/workflows");
    let mut found = vec![];
    for e in std::fs::read_dir(&dir).unwrap().flatten() {
        let name = e.file_name().to_string_lossy().to_string();
        found.extend(unpinned_actions(
            &name,
            &std::fs::read_to_string(e.path()).unwrap(),
        ));
    }
    assert!(found.is_empty(), "{found:#?}");
    // It fails on one planted.
    let planted = "    steps:\n      - uses: actions/checkout@v6\n      - uses: actions/cache@0057852bfaa89a56745cba8c7296529d2fc39830 # v4\n";
    assert_eq!(
        unpinned_actions("x.yml", planted),
        vec!["x.yml uses actions/checkout@v6"]
    );
}

/// Where `ci`'s gate breaks its rules (ADR 0076): `ci-ok` is the one check
/// main's branch rule requires, so it waits on every other job of the
/// run, runs whatever they did (a skipped or cancelled gate would pass a
/// required check), is named `ci-ok` only on a pull request's run (the
/// push run's twin can't stand in for it), and on a pull request from
/// this repository also reads the push run, where `check` and
/// `card-screenshots` ran.
fn ci_gate_breaks(ci: &str) -> Vec<String> {
    let mut jobs = vec![];
    let mut in_jobs = false;
    for l in ci.lines() {
        if l == "jobs:" {
            in_jobs = true;
            continue;
        }
        if in_jobs
            && let Some(name) = l.strip_prefix("  ").and_then(|r| r.strip_suffix(':'))
            && !name.starts_with(' ')
            && !name.starts_with('#')
        {
            jobs.push(name.to_string());
        }
    }
    let Some(gate) = ci.split("\n  ci-ok:\n").nth(1) else {
        return vec!["has no ci-ok job".into()];
    };
    // The gate's own lines, up to the next job.
    let gate: String = gate
        .lines()
        .take_while(|l| l.is_empty() || l.starts_with("    ") || l.starts_with("  #"))
        .collect::<Vec<_>>()
        .join("\n");
    let line = |key: &str| {
        gate.lines()
            .find_map(|l| {
                l.strip_prefix(&format!("    {key}:"))
                    .map(|r| r.trim().to_string())
            })
            .unwrap_or_default()
    };
    let mut found = vec![];
    let needs = line("needs");
    let needs: Vec<&str> = needs
        .trim_start_matches('[')
        .trim_end_matches(']')
        .split(',')
        .map(str::trim)
        .collect();
    for j in jobs.iter().filter(|j| *j != "ci-ok") {
        if !needs.contains(&j.as_str()) {
            found.push(format!("ci-ok doesn't wait on {j}"));
        }
    }
    if line("if") != "always()" {
        found.push("ci-ok can be skipped".into());
    }
    // `ci-ok` names a pull request's gate, and the gate of the run the
    // VulnHunter workflow starts on its own fix branch, where no pull
    // request run can start (ADR 0075 d9); every other run's is suffixed.
    let name = line("name");
    let vulnhunter = "(github.event_name == 'workflow_dispatch' && github.actor == 'github-actions[bot]' && startsWith(github.ref, 'refs/heads/vulnhunter/'))";
    let allowed = [
        "${{ github.event_name == 'pull_request' && 'ci-ok' || format('ci-ok ({0})', github.event_name) }}".to_string(),
        format!("${{{{ (github.event_name == 'pull_request' || {vulnhunter}) && 'ci-ok' || format('ci-ok ({{0}})', github.event_name) }}}}"),
    ];
    if !allowed.contains(&name) {
        found.push("ci-ok has the same name on every run".into());
    }
    if !gate.contains(".event == \"push\"") {
        found.push("ci-ok doesn't read the push run".into());
    }
    // A VulnHunter fix branch has no push run, only the bot's manual
    // run; waiting for a push run there fails the gate after its wait.
    if !gate.contains("vulnhunter/*) bot='github-actions[bot]' ;;")
        || !gate.contains(".event == \"workflow_dispatch\" and .actor.login == $bot")
    {
        found.push("ci-ok waits for a push run a VulnHunter branch never gets".into());
    }
    // Push and manual runs are made before the gate starts; one still
    // missing after five minutes never comes, so it stops waiting.
    if !gate.contains("\"$missing\" -ge 15 ]") {
        found.push("ci-ok waits for a run that never comes".into());
    }
    found
}

#[test]
fn ci_ok_passes_only_when_every_job_did() {
    let file = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../.github/workflows/ci.yml");
    let ci = std::fs::read_to_string(&file).expect("the ci workflow");
    assert!(ci_gate_breaks(&ci).is_empty(), "{:#?}", ci_gate_breaks(&ci));
    // It fails on each planted.
    let planted = ci.replace("needs: [changes, ", "needs: [");
    assert_eq!(
        ci_gate_breaks(&planted),
        vec!["ci-ok doesn't wait on changes"]
    );
    let planted = ci.replace("    if: always()\n", "    if: ${{ !cancelled() }}\n");
    assert_eq!(ci_gate_breaks(&planted), vec!["ci-ok can be skipped"]);
    let planted = format!("{ci}\n  late:\n    runs-on: ubuntu-latest\n");
    assert_eq!(ci_gate_breaks(&planted), vec!["ci-ok doesn't wait on late"]);
    // Only the VulnHunter bot's run on its own branch shares the name.
    let planted = ci.replace(" && github.actor == 'github-actions[bot]'", "");
    assert_eq!(
        ci_gate_breaks(&planted),
        vec!["ci-ok has the same name on every run"]
    );
    let planted = ci.replace("'refs/heads/vulnhunter/'", "'refs/heads/'");
    assert_eq!(
        ci_gate_breaks(&planted),
        vec!["ci-ok has the same name on every run"]
    );
    // On a VulnHunter branch it reads the bot's manual run.
    let planted = ci.replace("vulnhunter/*) bot='github-actions[bot]' ;;", "");
    assert_eq!(
        ci_gate_breaks(&planted),
        vec!["ci-ok waits for a push run a VulnHunter branch never gets"]
    );
    // A person's re-run of the bot's run changes its triggering actor,
    // not its actor, and must still count.
    let planted = ci.replace(".actor.login == $bot", ".triggering_actor.login == $bot");
    assert_eq!(
        ci_gate_breaks(&planted),
        vec!["ci-ok waits for a push run a VulnHunter branch never gets"]
    );
    // A run that was never made isn't waited for.
    let planted = ci.replace("\"$missing\" -ge 15", "\"$missing\" -ge 150");
    assert_eq!(
        ci_gate_breaks(&planted),
        vec!["ci-ok waits for a run that never comes"]
    );
}

/// Where the Dependabot merge workflow breaks its rules (ADR 0074): it
/// runs no code from a pull request, so it checks nothing out and is
/// never started by one; it merges only the commit CI tested, only a
/// Dependabot branch's, and asks main's CI to run after it merges, since
/// a merge by the workflow's own token starts no run of its own. It
/// labels what it merges `security-autofix` first (ADR 0076).
fn merge_workflow_breaks(workflow: &str) -> Vec<&'static str> {
    let has = |s: &str| workflow.contains(s);
    let mut found = vec![];
    if has("actions/checkout") || has("git clone") || has("git fetch") {
        found.push("checks code out");
    }
    let started_by_a_pull_request = workflow.lines().any(|l| {
        let l = l.trim();
        l.starts_with("pull_request:")
            || l.starts_with("pull_request_target")
            || l.starts_with("on: pull_request")
    });
    if started_by_a_pull_request {
        found.push("is started by a pull request");
    }
    if !has("workflow_run:") || !has("workflows: [ci]") {
        found.push("doesn't wait for ci");
    }
    if !has(r#"-f sha="$sha""#) {
        found.push("merges without naming the tested commit");
    }
    if !has(r#""dependabot[bot]""#)
        || !has("startsWith(github.event.workflow_run.head_branch, 'dependabot/')")
    {
        found.push("doesn't keep to Dependabot's branches");
    }
    if !has("actions/workflows/ci.yml/dispatches") {
        found.push("leaves main's ci unrun");
    }
    if !has("labels[]=security-autofix") {
        found.push("merges without the security-autofix label");
    }
    found
}

#[test]
fn dependabot_merges_only_what_ci_tested_and_runs_none_of_its_code() {
    let file =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../.github/workflows/dependabot-merge.yml");
    let workflow = std::fs::read_to_string(&file).expect("the Dependabot merge workflow");
    assert!(
        merge_workflow_breaks(&workflow).is_empty(),
        "{:#?}",
        merge_workflow_breaks(&workflow)
    );
    // It fails on one planted.
    let planted = workflow.replace(
        "    steps:\n",
        "    steps:\n      - uses: actions/checkout@3d3c42e5aac5ba805825da76410c181273ba90b1 # v7.0.1\n",
    );
    assert_eq!(merge_workflow_breaks(&planted), vec!["checks code out"]);
    let planted = workflow.replace(
        "  workflow_run:\n",
        "  pull_request_target:\n  workflow_run:\n",
    );
    assert_eq!(
        merge_workflow_breaks(&planted),
        vec!["is started by a pull request"]
    );
    let planted = workflow.replace(r#"-f sha="$sha""#, "");
    assert_eq!(
        merge_workflow_breaks(&planted),
        vec!["merges without naming the tested commit"]
    );
    let planted = workflow.replace("labels[]=security-autofix", "labels[]=dependencies");
    assert_eq!(
        merge_workflow_breaks(&planted),
        vec!["merges without the security-autofix label"]
    );
}

fn workflow(name: &str) -> String {
    let file = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../.github/workflows")
        .join(name);
    std::fs::read_to_string(&file).unwrap_or_else(|_| panic!("the workflow {name}"))
}

/// A workflow's jobs, by name: each job's own lines, up to the next job.
fn jobs(workflow: &str) -> Vec<(String, String)> {
    let mut out: Vec<(String, String)> = vec![];
    let mut in_jobs = false;
    for line in workflow.lines() {
        if line == "jobs:" {
            in_jobs = true;
            continue;
        }
        if !in_jobs {
            continue;
        }
        let top = !line.starts_with(' ') && !line.trim().is_empty() && !line.starts_with('#');
        if top {
            in_jobs = false;
            continue;
        }
        let job = line.starts_with("  ")
            && !line.starts_with("   ")
            && !line.trim().starts_with('#')
            && line.trim_end().ends_with(':');
        if job {
            out.push((line.trim().trim_end_matches(':').to_string(), String::new()));
        } else if let Some((_, body)) = out.last_mut() {
            body.push_str(line);
            body.push('\n');
        }
    }
    out
}

/// Whether a workflow is started by a pull request's own event.
fn started_by_a_pull_request(workflow: &str) -> bool {
    workflow.lines().any(|l| {
        let l = l.trim();
        l.starts_with("pull_request:")
            || l.starts_with("pull_request_target")
            || l.starts_with("on: pull_request")
    })
}

/// The commit VulnHunter is pinned to (`.github/vulnhunter/pin`), if the
/// pin names Capital One's repository and a whole commit SHA.
fn vulnhunter_pin(pin: &str) -> Option<String> {
    let value = |key: &str| {
        pin.lines()
            .filter(|l| !l.trim_start().starts_with('#'))
            .find_map(|l| l.trim().strip_prefix(key)?.strip_prefix('='))
            .map(str::trim)
    };
    let commit = value("commit")?;
    (value("repository") == Some("capitalone/VulnHunter")
        && commit.len() == 40
        && commit
            .bytes()
            .all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase()))
    .then(|| commit.to_string())
}

/// Where the weekly VulnHunter workflow breaks its rules (ADR 0075): it is
/// started only by the schedule or by hand, never by a pull request; its
/// token holds nothing by default; a job that runs Claude has a token
/// that can only read, keeps no git credential and gives Claude no shell;
/// it reaches Anthropic by workload identity federation, the API key only
/// while no federation rule is set, and only such a job may ask GitHub
/// for an identity token;
/// VulnHunter is fetched only at the pinned commit, which is checked; a
/// patch is checked before it is uploaded and again before it is pushed;
/// and a fix's branch gets its `ci` run.
fn vulnhunter_workflow_breaks(workflow: &str) -> Vec<String> {
    let mut found = vec![];
    if started_by_a_pull_request(workflow) {
        found.push("is started by a pull request".to_string());
    }
    if !workflow.contains("\npermissions: {}\n") {
        found.push("gives its token something by default".to_string());
    }
    for (name, body) in jobs(workflow) {
        let identity = body.lines().any(|l| l.trim() == "id-token: write");
        if !body.contains("anthropics/claude-code-action@") {
            if identity {
                found.push(format!(
                    "{name} asks for an identity token without running Claude"
                ));
            }
            if body.contains("secrets.CLAUDE_CODE_OAUTH_TOKEN")
                || body.contains("secrets.ANTHROPIC_API_KEY")
            {
                found.push(format!(
                    "{name} gets a Claude credential without running Claude"
                ));
            }
            continue;
        }
        // The owner's Claude plan, when its token is set, wins over the
        // rule and the key; it is passed as is, to the action alone.
        let plan = body.matches("secrets.CLAUDE_CODE_OAUTH_TOKEN").count();
        if plan != 1
            || !body.contains("claude_code_oauth_token: ${{ secrets.CLAUDE_CODE_OAUTH_TOKEN }}")
        {
            found.push(format!("{name} can't run on the owner's Claude plan"));
        }
        let federated = identity
            && body
                .contains("anthropic_federation_rule_id: ${{ vars.ANTHROPIC_FEDERATION_RULE_ID }}")
            && body.contains("anthropic_organization_id: ${{ vars.ANTHROPIC_ORGANIZATION_ID }}");
        let keys = body.matches("secrets.ANTHROPIC_API_KEY").count();
        let key_only_without_a_rule = body.contains(
            "anthropic_api_key: ${{ vars.ANTHROPIC_FEDERATION_RULE_ID == '' && secrets.ANTHROPIC_API_KEY || '' }}",
        );
        if !federated || keys != usize::from(key_only_without_a_rule) || keys != 1 {
            found.push(format!(
                "{name} doesn't reach Anthropic by federation, with the key only as a fallback"
            ));
        }
        let writes = body.lines().any(|l| {
            let l = l.trim();
            !l.starts_with('#') && l.ends_with(": write") && l != "id-token: write"
        });
        if writes {
            found.push(format!("{name} runs Claude with a token that can write"));
        }
        let checkouts = body.matches("uses: actions/checkout@").count();
        if checkouts != body.matches("persist-credentials: false").count() {
            found.push(format!("{name} keeps a git credential beside Claude"));
        }
        let tools = body
            .lines()
            .find_map(|l| l.split("--tools ").nth(1))
            .map(|t| t.split_whitespace().next().unwrap_or("").trim_matches('"'));
        match tools {
            Some(t) if !t.split(',').any(|t| t.trim() == "Bash") => {}
            _ => found.push(format!(
                "{name} doesn't keep Claude to its tools without a shell"
            )),
        }
        // The tree here is what Claude wrote, beside an identity token: a
        // toolchain it could name has no place in this job.
        if body.contains("rustfmt") || body.contains("cargo fmt") {
            found.push(format!("{name} formats what Claude wrote beside Claude"));
        }
        // A run ends with Claude's turn: a helper left in the background
        // is cut off with its results unwritten.
        let helpers = tools.is_some_and(|t| t.split(',').any(|t| t.trim() == "Agent"));
        if helpers && !body.contains("CLAUDE_CODE_DISABLE_BACKGROUND_TASKS: \"1\"") {
            found.push(format!("{name} lets Claude stop while its helpers work"));
        }
    }
    let pinned_fetch = workflow.contains("repository: capitalone/VulnHunter")
        && workflow.contains("ref: ${{ steps.pin.outputs.commit }}")
        && workflow.contains(r#"git -C .vulnhunter rev-parse HEAD)" = "$COMMIT""#);
    if !pinned_fetch || workflow.contains("git clone") {
        found.push("doesn't fetch VulnHunter at its pinned commit".to_string());
    }
    if workflow
        .matches("scripts/vulnhunter.py check-patch")
        .count()
        < 2
    {
        found.push("pushes a patch it didn't check twice".to_string());
    }
    if !workflow.contains("actions/workflows/ci.yml/dispatches") {
        found.push("leaves a fix's ci unrun".to_string());
    }
    // Every finding a run files has its fix tried (ADR 0075 d14): the
    // most a run tries is the most it files, by the script's own number.
    let most = std::fs::read_to_string(
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../scripts/vulnhunter.py"),
    )
    .ok()
    .and_then(|s| {
        s.lines().find_map(|l| {
            l.strip_prefix("MAX_NEW_ISSUES = ")?
                .trim()
                .parse::<u32>()
                .ok()
        })
    });
    let tries_all = most.is_some_and(|n| {
        workflow.contains(&format!("MAX_FIXES: ${{{{ inputs.max_fixes || {n} }}}}"))
    });
    if !tries_all {
        found.push("tries fewer fixes than a run files".to_string());
    }
    // Where a fix opened no pull request its issue is told why, by a job
    // that runs after the push, runs no model (checked above, as every
    // job's is) and whose token writes issues and nothing else.
    let tells = jobs(workflow).into_iter().find(|(name, _)| name == "tell");
    match tells {
        Some((_, body)) => {
            let writes: Vec<&str> = body
                .lines()
                .filter_map(|l| l.split(" #").next())
                .map(str::trim)
                .filter(|l| l.ends_with(": write"))
                .collect();
            if writes != ["issues: write"] {
                found.push("tell's token writes more than issues".to_string());
            }
            if !body.contains("needs: [file, fix, pr]")
                || !body.contains("scripts/vulnhunter.py tell ")
            {
                found.push("tell doesn't say why a fix opened no pull request".to_string());
            }
        }
        None => found.push("tells no issue why its fix opened no pull request".to_string()),
    }
    // Claude has no shell, so the job that pushes a fix formats it, after
    // the patch is checked and applied, and checks it again before the
    // push.
    let formatted = jobs(workflow).into_iter().any(|(_, body)| {
        let at = |s: &str| body.find(s);
        let (Some(applied), Some(fmt), Some(push)) = (
            at("git apply --index"),
            at("xargs -0 -r rustfmt"),
            at("git push origin"),
        ) else {
            return false;
        };
        applied < fmt && fmt < push && body[fmt..push].contains("scripts/vulnhunter.py check-patch")
    });
    if !formatted {
        found.push("pushes a fix it didn't format and check again".to_string());
    }
    found
}

#[test]
fn vulnhunter_runs_claude_without_a_way_to_write_and_from_a_pinned_copy() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let pin = std::fs::read_to_string(root.join(".github/vulnhunter/pin")).expect("the pin");
    assert!(vulnhunter_pin(&pin).is_some(), "{pin}");
    assert_eq!(
        vulnhunter_pin("repository=capitalone/VulnHunter\ncommit=main\n"),
        None
    );
    assert_eq!(
        vulnhunter_pin(&pin.replace("capitalone/VulnHunter", "someone/VulnHunter")),
        None
    );

    let workflow = workflow("vulnhunter.yml");
    let breaks = vulnhunter_workflow_breaks(&workflow);
    assert!(breaks.is_empty(), "{breaks:#?}");
    // It fails on each one planted.
    let planted = workflow.replace(
        "    permissions:\n      contents: read\n      # An identity token",
        "    permissions:\n      contents: write\n      # An identity token",
    );
    assert!(
        vulnhunter_workflow_breaks(&planted)
            .iter()
            .any(|b| b.ends_with("runs Claude with a token that can write")),
        "{planted}"
    );
    let planted = workflow.replacen("--tools Read,", "--tools Bash,Read,", 1);
    assert!(
        vulnhunter_workflow_breaks(&planted)
            .iter()
            .any(|b| b.ends_with("without a shell"))
    );
    let planted = workflow.replace(
        "          path: .vulnhunter\n          persist-credentials: false\n",
        "          path: .vulnhunter\n",
    );
    assert!(
        vulnhunter_workflow_breaks(&planted)
            .iter()
            .any(|b| b.ends_with("keeps a git credential beside Claude"))
    );
    let planted = workflow.replace("ref: ${{ steps.pin.outputs.commit }}", "ref: main");
    assert_eq!(
        vulnhunter_workflow_breaks(&planted),
        vec!["doesn't fetch VulnHunter at its pinned commit"]
    );
    let planted = workflow.replace(
        "anthropic_api_key: ${{ vars.ANTHROPIC_FEDERATION_RULE_ID == '' && secrets.ANTHROPIC_API_KEY || '' }}",
        "anthropic_api_key: ${{ secrets.ANTHROPIC_API_KEY }}",
    );
    assert!(
        vulnhunter_workflow_breaks(&planted)
            .iter()
            .any(|b| b.ends_with("with the key only as a fallback")),
        "a key passed beside a federation rule wins over it"
    );
    let planted = workflow.replacen("      id-token: write\n", "", 1);
    assert!(
        vulnhunter_workflow_breaks(&planted)
            .iter()
            .any(|b| b.ends_with("with the key only as a fallback"))
    );
    let planted = workflow.replace(
        "      issues: write\n",
        "      issues: write\n      id-token: write\n",
    );
    assert!(
        vulnhunter_workflow_breaks(&planted)
            .iter()
            .any(|b| b.ends_with("asks for an identity token without running Claude"))
    );
    let planted = workflow.replace("CLAUDE_CODE_DISABLE_BACKGROUND_TASKS: \"1\"", "");
    assert_eq!(
        vulnhunter_workflow_breaks(&planted),
        vec!["scan lets Claude stop while its helpers work"]
    );
    let planted = workflow.replacen(
        "claude_code_oauth_token: ${{ secrets.CLAUDE_CODE_OAUTH_TOKEN }}",
        "",
        1,
    );
    assert_eq!(
        vulnhunter_workflow_breaks(&planted),
        vec!["scan can't run on the owner's Claude plan"]
    );
    let planted = workflow.replace(
        "      issues: write\n",
        "      issues: write\n    env:\n      T: ${{ secrets.CLAUDE_CODE_OAUTH_TOKEN }}\n",
    );
    assert!(
        vulnhunter_workflow_breaks(&planted)
            .iter()
            .any(|b| b.ends_with("gets a Claude credential without running Claude"))
    );
    let planted = workflow.replace("on:\n", "on:\n  pull_request:\n");
    assert_eq!(
        vulnhunter_workflow_breaks(&planted),
        vec!["is started by a pull request"]
    );
    let planted = workflow.replace("xargs -0 -r rustfmt", "xargs -0 -r true");
    assert_eq!(
        vulnhunter_workflow_breaks(&planted),
        vec!["pushes a fix it didn't format and check again"]
    );
    // Every finding filed has its fix tried, and an issue whose fix
    // opened no pull request is told why by a job that only writes
    // issues (ADR 0075 d14).
    let planted = workflow.replace("inputs.max_fixes || 10", "inputs.max_fixes || 3");
    assert_eq!(
        vulnhunter_workflow_breaks(&planted),
        vec!["tries fewer fixes than a run files"]
    );
    let planted = workflow.replace(
        "      contents: read # the script, and which fix branches exist\n",
        "      contents: write\n",
    );
    assert_eq!(
        vulnhunter_workflow_breaks(&planted),
        vec!["tell's token writes more than issues"]
    );
    let planted = workflow.replace("scripts/vulnhunter.py tell ", "true ");
    assert_eq!(
        vulnhunter_workflow_breaks(&planted),
        vec!["tell doesn't say why a fix opened no pull request"]
    );
    let planted = workflow.replace("\n  tell:\n", "\n  told:\n");
    assert_eq!(
        vulnhunter_workflow_breaks(&planted),
        vec!["tells no issue why its fix opened no pull request"]
    );
    let planted = workflow.replacen(
        "      - name: Say how Claude's run went\n        if: always() && steps.claude.outcome != 'skipped'\n        env:\n          EXECUTION_FILE",
        "      - run: cargo fmt --all\n      - name: Say how Claude's run went\n        if: always() && steps.claude.outcome != 'skipped'\n        env:\n          EXECUTION_FILE",
        2,
    );
    assert!(
        vulnhunter_workflow_breaks(&planted)
            .iter()
            .any(|b| b == "fix formats what Claude wrote beside Claude"),
        "{planted}"
    );
}

/// Where the VulnHunter workflow could make a finding public while
/// publishing is off (ADR 0075): it publishes by default, and when the
/// owner sets `VULNHUNTER_PUBLISH` to `false` a job that can open an issue
/// or a pull request, or push, doesn't run; Claude's output stays out of
/// the log and the step summary, the scan won't run under debug logging,
/// which would print it, and what the scan found leaves the runner only
/// sealed, since a public repository's artifacts are public too.
fn vulnhunter_secrecy_breaks(workflow: &str) -> Vec<String> {
    let publish = "vars.VULNHUNTER_PUBLISH != 'false'";
    let mut found = vec![];
    for (name, body) in jobs(workflow) {
        let gated = body
            .lines()
            .take_while(|l| !l.trim_start().starts_with("steps:"))
            .any(|l| l.trim_start().starts_with("if:") && l.contains(publish));
        let writes = ["contents: write", "issues: write", "pull-requests: write"]
            .iter()
            .any(|w| body.contains(w));
        if writes && !gated {
            found.push(format!("{name} publishes when publishing is off"));
        }
        let steps: Vec<&str> = body.split("\n      - ").skip(1).collect();
        for step in &steps {
            if step.contains("actions/upload-artifact@")
                && !gated
                && !step.contains(publish)
                && !step.contains("path: ${{ runner.temp }}/known\n")
                && !step.contains("path: ${{ runner.temp }}/sealed\n")
            {
                found.push(format!("{name} uploads findings in the clear"));
            }
            if step.contains("anthropics/claude-code-action@")
                && !(step.contains("show_full_output: \"false\"")
                    && step.contains("display_report: \"false\""))
            {
                found.push(format!("{name} shows Claude's output"));
            }
        }
        for step in &steps {
            let reads_output =
                step.contains("execution_file") || step.contains("claude-execution-output");
            if reads_output && !step.contains("scripts/vulnhunter.py why ") {
                found.push(format!("{name} reads Claude's output"));
            }
            // Claude's words go in the log only while publishing, when
            // what it finds is filed in public anyway.
            let detail = step.matches("--detail").count();
            let gated_detail = step
                .matches("vars.VULNHUNTER_PUBLISH != 'false' && '--detail'")
                .count();
            if detail != gated_detail {
                found.push(format!("{name} logs Claude's words when publishing is off"));
            }
        }
        let claude_steps = steps
            .iter()
            .filter(|s| s.contains("anthropics/claude-code-action@"))
            .count();
        let says_why = steps
            .iter()
            .filter(|s| s.contains("scripts/vulnhunter.py why "))
            .count();
        if claude_steps != says_why {
            found.push(format!("{name} doesn't say why Claude stopped"));
        }
        if body.contains("anthropics/claude-code-action@")
            && !gated
            && !body.contains("runner.debug == '1'")
        {
            found.push(format!("{name} runs Claude under debug logging"));
        }
    }
    let sealed = workflow.contains("secrets.VULNHUNTER_RESULTS_KEY")
        && workflow.contains("--symmetric --cipher-algo AES256")
        && workflow.contains("scripts/vulnhunter.py file --dry-run");
    if !sealed {
        found.push("doesn't seal what the scan found".to_string());
    }
    found
}

#[test]
fn vulnhunter_keeps_its_findings_private_when_publishing_is_off() {
    let workflow = workflow("vulnhunter.yml");
    let breaks = vulnhunter_secrecy_breaks(&workflow);
    assert!(breaks.is_empty(), "{breaks:#?}");
    // Only the script's `why`, which says no more than why a refused start
    // was refused, reads what Claude wrote.
    let planted = workflow.replace("scripts/vulnhunter.py why ", "cat ");
    assert!(
        vulnhunter_secrecy_breaks(&planted)
            .iter()
            .any(|b| b.ends_with("reads Claude's output")),
        "{planted}"
    );
    // It fails on each one planted.
    let planted = workflow.replace("    if: vars.VULNHUNTER_PUBLISH != 'false'\n", "");
    assert!(
        vulnhunter_secrecy_breaks(&planted)
            .iter()
            .any(|b| b == "file publishes when publishing is off"),
        "{:#?}",
        vulnhunter_secrecy_breaks(&planted)
    );
    let planted = workflow.replace(
        "path: ${{ runner.temp }}/sealed\n",
        "path: ${{ runner.temp }}/vulnhunt\n",
    );
    assert_eq!(
        vulnhunter_secrecy_breaks(&planted),
        vec!["scan uploads findings in the clear"]
    );
    let planted = workflow.replacen(
        "show_full_output: \"false\"",
        "show_full_output: \"true\"",
        1,
    );
    assert_eq!(
        vulnhunter_secrecy_breaks(&planted),
        vec!["scan shows Claude's output"]
    );
    let planted = workflow.replace("runner.debug == '1'", "false");
    assert_eq!(
        vulnhunter_secrecy_breaks(&planted),
        vec!["scan runs Claude under debug logging"]
    );
    let planted = workflow.replace("secrets.VULNHUNTER_RESULTS_KEY", "secrets.NONE");
    assert_eq!(
        vulnhunter_secrecy_breaks(&planted),
        vec!["doesn't seal what the scan found"]
    );
    let planted = workflow.replacen(
        "${{ vars.VULNHUNTER_PUBLISH != 'false' && '--detail' || '' }}",
        "--detail",
        1,
    );
    assert_eq!(
        vulnhunter_secrecy_breaks(&planted),
        vec!["scan logs Claude's words when publishing is off"]
    );
}

/// Where the security-fix merge breaks its rules (ADR 0075): like the
/// Dependabot merge (ADR 0074) it runs no code from a pull request and
/// merges only the commit CI tested, then starts main's `ci`; and it
/// merges only a VulnHunter fix, labelled for it, that the repository's
/// owner approved at that very commit. Its token may write issues, and
/// nothing past what the merge needs: GitHub closes the issue a fix names
/// (`Fixes #N`) only when whoever merges it may close an issue, and says
/// nothing when it may not (#249 stayed open after #258 merged).
fn security_merge_breaks(workflow: &str) -> Vec<&'static str> {
    let has = |s: &str| workflow.contains(s);
    let mut found = vec![];
    let merge = jobs(workflow)
        .into_iter()
        .find(|(name, _)| name == "merge")
        .map(|(_, job)| job)
        .unwrap_or_default();
    if !granted(&merge).contains(&"issues: write") {
        found.push("can't close the issue a fix names");
    }
    if !has("\npermissions: {}\n")
        || granted(&merge)
            != [
                "actions: write",
                "checks: read",
                "contents: write",
                "issues: write",
                "pull-requests: write",
                "statuses: read",
            ]
    {
        found.push("gives its token something else than the merge needs");
    }
    if has("actions/checkout") || has("git clone") || has("git fetch") {
        found.push("checks code out");
    }
    if started_by_a_pull_request(workflow) {
        found.push("is started by a pull request");
    }
    if !has("workflow_run:") || !has("workflows: [ci, security-fix-review]") {
        found.push("doesn't wait for ci and the review");
    }
    if !has(r#"-f sha="$sha""#) {
        found.push("merges without naming the tested commit");
    }
    if !has("startsWith(github.event.workflow_run.head_branch, 'vulnhunter/')")
        || !has(r#""security-autofix""#)
    {
        found.push("doesn't keep to VulnHunter's labelled fixes");
    }
    if !has(r#"--arg owner "$OWNER""#) || !has(".commit_id == $sha") || !has(r#""APPROVED""#) {
        found.push("merges without the owner's approval of the tested commit");
    }
    if !has("actions/workflows/ci.yml/dispatches") {
        found.push("leaves main's ci unrun");
    }
    found
}

#[test]
fn a_security_fix_merges_only_on_the_owners_approval_of_what_ci_tested() {
    let workflow = workflow("security-fix-merge.yml");
    assert!(
        security_merge_breaks(&workflow).is_empty(),
        "{:#?}",
        security_merge_breaks(&workflow)
    );
    let planted = workflow.replace(".commit_id == $sha", "true");
    assert_eq!(
        security_merge_breaks(&planted),
        vec!["merges without the owner's approval of the tested commit"]
    );
    let planted = workflow.replace(
        "    steps:\n",
        "    steps:\n      - uses: actions/checkout@3d3c42e5aac5ba805825da76410c181273ba90b1 # v7.0.1\n",
    );
    assert_eq!(security_merge_breaks(&planted), vec!["checks code out"]);
    let planted = workflow.replace(r#"-f sha="$sha""#, "");
    assert_eq!(
        security_merge_breaks(&planted),
        vec!["merges without naming the tested commit"]
    );
    let planted = workflow.replace("      issues: write # close the issue a fix names\n", "");
    assert_eq!(
        security_merge_breaks(&planted),
        vec![
            "can't close the issue a fix names",
            "gives its token something else than the merge needs"
        ]
    );
    let planted = workflow.replace("      checks: read\n", "      checks: write\n");
    assert_eq!(
        security_merge_breaks(&planted),
        vec!["gives its token something else than the merge needs"]
    );

    // The review signal only says a review happened: it holds no token,
    // no secret and no Action, since a pull request's own copy of it runs.
    let signal = workflow_text_breaks_signal(&workflow_signal());
    assert!(signal.is_empty(), "{signal:#?}");
    let planted = workflow_signal().replace("permissions: {}", "permissions: write-all");
    assert_eq!(
        workflow_text_breaks_signal(&planted),
        vec!["gives its token something"]
    );
    let planted = format!(
        "{}      - run: echo ${{{{ secrets.ANTHROPIC_API_KEY }}}}\n",
        workflow_signal()
    );
    assert_eq!(
        workflow_text_breaks_signal(&planted),
        vec!["reaches a secret, a token or an Action"]
    );
}

/// Where the VulnHunter badge's workflow breaks its rules (ADR 0075 d12):
/// it runs when a `vulnhunter` run ends or by hand, never on a pull
/// request; it runs no Action and no code of the repository's, names no
/// secret, gives its token only `contents: write` and `actions: read`,
/// reads the date from the newest passing `vulnhunter` run on main, and
/// pushes only to the `badges` branch (whose other files it keeps:
/// `every_badge_the_readme_reads_is_written_and_no_writer_drops_anothers`).
fn vulnhunter_badge_breaks(workflow: &str) -> Vec<&'static str> {
    let mut found = vec![];
    if started_by_a_pull_request(workflow) || !workflow.contains("    workflows: [vulnhunter]\n") {
        found.push("isn't started by a vulnhunter run");
    }
    if workflow.contains("uses:") {
        found.push("runs an Action");
    }
    if workflow.contains("secrets.")
        || workflow.contains("ANTHROPIC_")
        || workflow.contains("CLAUDE_CODE_")
    {
        found.push("names a secret");
    }
    let granted: Vec<&str> = workflow
        .lines()
        .map(str::trim)
        .filter(|l| {
            [
                "contents:",
                "actions:",
                "issues:",
                "pull-requests:",
                "id-token:",
                "checks:",
                "statuses:",
                "packages:",
                "deployments:",
                "pages:",
                "security-events:",
                "attestations:",
                "discussions:",
            ]
            .iter()
            .any(|k| l.starts_with(k))
        })
        .map(|l| l.split('#').next().unwrap_or("").trim())
        .collect();
    let mut sorted = granted.clone();
    sorted.sort_unstable();
    if !workflow.contains("\npermissions: {}\n")
        || workflow.contains("write-all")
        || workflow.contains("read-all")
        || sorted != ["actions: read", "contents: write"]
    {
        found.push("gives its token more than it needs");
    }
    if !workflow.contains("actions/workflows/vulnhunter.yml/runs?branch=main&status=success") {
        found.push("doesn't read the newest passing scan on main");
    }
    let pushes: Vec<&str> = workflow
        .lines()
        .filter(|l| l.contains("git ") && l.contains(" push"))
        .collect();
    if pushes.is_empty()
        || pushes
            .iter()
            .any(|l| !l.trim_end().ends_with(" HEAD:refs/heads/badges"))
    {
        found.push("pushes somewhere other than the badges branch");
    }
    found
}

#[test]
fn the_vulnhunter_badge_runs_no_code_and_writes_only_its_branch() {
    let workflow = workflow("vulnhunter-badge.yml");
    assert!(
        vulnhunter_badge_breaks(&workflow).is_empty(),
        "{:#?}",
        vulnhunter_badge_breaks(&workflow)
    );
    // It fails on each one planted.
    let planted = workflow.replace(
        "  workflow_dispatch:\n",
        "  workflow_dispatch:\n  pull_request:\n",
    );
    assert_eq!(
        vulnhunter_badge_breaks(&planted),
        vec!["isn't started by a vulnhunter run"]
    );
    let planted = workflow.replace(
        "    steps:\n",
        "    steps:\n      - uses: actions/checkout@3d3c42e5aac5ba805825da76410c181273ba90b1 # v7.0.1\n",
    );
    assert_eq!(vulnhunter_badge_breaks(&planted), vec!["runs an Action"]);
    let planted = workflow.replace(
        "GH_TOKEN: ${{ github.token }}",
        "GH_TOKEN: ${{ secrets.PAT }}",
    );
    assert_eq!(vulnhunter_badge_breaks(&planted), vec!["names a secret"]);
    let planted = workflow.replace(
        "      actions: read",
        "      actions: read\n      pull-requests: write",
    );
    assert_eq!(
        vulnhunter_badge_breaks(&planted),
        vec!["gives its token more than it needs"]
    );
    let planted = workflow.replace("&status=success", "");
    assert_eq!(
        vulnhunter_badge_breaks(&planted),
        vec!["doesn't read the newest passing scan on main"]
    );
    let planted = workflow.replace("HEAD:refs/heads/badges", "HEAD:refs/heads/main");
    assert_eq!(
        vulnhunter_badge_breaks(&planted),
        vec!["pushes somewhere other than the badges branch"]
    );
}

/// Where the `badges` workflow breaks its rules (ADR 0090): it runs on a
/// push to main or by hand, never on a pull request, and both its jobs
/// only on main; the job that runs the repository's code can only read;
/// the job that writes runs no Action and no code of the repository's,
/// takes the three numbers only as digits, never inside its script, and
/// pushes only to the `badges` branch; nothing names a secret.
fn badges_workflow_breaks(workflow: &str) -> Vec<&'static str> {
    let mut found = vec![];
    if started_by_a_pull_request(workflow)
        || !workflow.contains("\non:\n  push:\n    branches: [main]\n  workflow_dispatch:\n")
        || workflow.contains("workflow_run:")
        || workflow.contains("schedule:")
    {
        found.push("isn't started only by a push to main or by hand");
    }
    if workflow.contains("secrets.") {
        found.push("names a secret");
    }
    let jobs = jobs(workflow);
    let job = |name: &str| {
        jobs.iter()
            .find(|(n, _)| n == name)
            .map(|(_, body)| body.as_str())
            .unwrap_or("")
    };
    let (measure, publish) = (job("measure"), job("publish"));
    if jobs.len() != 2 || measure.is_empty() || publish.is_empty() {
        found.push("isn't one job that measures and one that publishes");
        return found;
    }
    if !measure.contains("    if: github.ref == 'refs/heads/main'\n")
        || !publish.contains("    needs: measure\n")
        || publish.contains("always()")
    {
        found.push("runs somewhere other than main");
    }
    if !workflow.contains("\npermissions: {}\n")
        || workflow.contains("write-all")
        || workflow.contains("read-all")
        || granted(measure) != ["contents: read"]
        || granted(publish) != ["contents: write"]
    {
        found.push("gives a token more than it needs");
    }
    if publish.contains("uses:")
        || ["cargo ", "make ", "scripts/", "git clone", "npm ", "python"]
            .iter()
            .any(|w| publish.contains(w))
    {
        found.push("runs code where it can write");
    }
    // What `measure` hands on reaches `publish` only as three variables,
    // each refused unless it is digits.
    let handed: Vec<&str> = workflow
        .lines()
        .map(str::trim)
        .filter(|l| l.contains("needs.measure.outputs"))
        .collect();
    let mut sorted = handed.clone();
    sorted.sort_unstable();
    if sorted
        != [
            "COVERAGE: ${{ needs.measure.outputs.coverage }}",
            "EVALS: ${{ needs.measure.outputs.evals }}",
            "FEATURES: ${{ needs.measure.outputs.features }}",
        ]
        || !publish.contains(r#"[[ "$COVERAGE" =~ ^(100|[0-9]{1,2})$ ]] || refuse"#)
        || !publish.contains(r#"[[ "$FEATURES" =~ ^[0-9]{1,4}$ ]] || refuse"#)
        || !publish.contains(r#"[[ "$EVALS" =~ ^[0-9]{1,4}$ ]] || refuse"#)
    {
        found.push("writes something it didn't check is a number");
    }
    let pushes: Vec<&str> = workflow
        .lines()
        .filter(|l| l.contains("git ") && l.contains(" push"))
        .collect();
    if pushes.is_empty()
        || measure.contains(" push")
        || pushes
            .iter()
            .any(|l| !l.trim_end().ends_with(" HEAD:refs/heads/badges"))
    {
        found.push("pushes somewhere other than the badges branch");
    }
    found
}

/// The permissions a job's lines give its token, sorted.
fn granted(job: &str) -> Vec<&str> {
    let mut granted: Vec<&str> = job
        .lines()
        .map(str::trim)
        .filter(|l| {
            [
                "contents:",
                "actions:",
                "issues:",
                "pull-requests:",
                "id-token:",
                "checks:",
                "statuses:",
                "packages:",
                "deployments:",
                "pages:",
                "security-events:",
                "attestations:",
                "discussions:",
            ]
            .iter()
            .any(|k| l.starts_with(k))
        })
        .map(|l| l.split('#').next().unwrap_or("").trim())
        .collect();
    granted.sort_unstable();
    granted
}

#[test]
fn the_badges_are_measured_without_a_way_to_write_and_published_as_numbers() {
    let workflow = workflow("badges.yml");
    assert!(
        badges_workflow_breaks(&workflow).is_empty(),
        "{:#?}",
        badges_workflow_breaks(&workflow)
    );
    // It fails on each one planted.
    let planted = workflow.replace(
        "  workflow_dispatch:\n",
        "  workflow_dispatch:\n  pull_request:\n",
    );
    assert_eq!(
        badges_workflow_breaks(&planted),
        vec!["isn't started only by a push to main or by hand"]
    );
    let planted = workflow.replace("    branches: [main]\n", "");
    assert_eq!(
        badges_workflow_breaks(&planted),
        vec!["isn't started only by a push to main or by hand"]
    );
    let planted = workflow.replace(
        "GH_TOKEN: ${{ github.token }}",
        "GH_TOKEN: ${{ secrets.PAT }}",
    );
    assert_eq!(badges_workflow_breaks(&planted), vec!["names a secret"]);
    let planted = workflow.replace("    if: github.ref == 'refs/heads/main'\n", "");
    assert_eq!(
        badges_workflow_breaks(&planted),
        vec!["runs somewhere other than main"]
    );
    let planted = workflow.replace("      contents: read", "      contents: write");
    assert_eq!(
        badges_workflow_breaks(&planted),
        vec!["gives a token more than it needs"]
    );
    let planted = workflow.replace(
        "      contents: write",
        "      contents: write\n      actions: write",
    );
    assert_eq!(
        badges_workflow_breaks(&planted),
        vec!["gives a token more than it needs"]
    );
    let planted = workflow.replace(
        "      - name: Write the badges\n",
        "      - uses: actions/checkout@3d3c42e5aac5ba805825da76410c181273ba90b1 # v7.0.1\n      - name: Write the badges\n",
    );
    assert_eq!(
        badges_workflow_breaks(&planted),
        vec!["runs code where it can write"]
    );
    let planted = workflow.replace(
        "          dir=$(mktemp -d)\n",
        "          echo \"${{ needs.measure.outputs.coverage }}\"\n          dir=$(mktemp -d)\n",
    );
    assert_eq!(
        badges_workflow_breaks(&planted),
        vec!["writes something it didn't check is a number"]
    );
    let planted = workflow.replace(r#"[[ "$EVALS" =~ ^[0-9]{1,4}$ ]] || refuse evals"#, "");
    assert_eq!(
        badges_workflow_breaks(&planted),
        vec!["writes something it didn't check is a number"]
    );
    let planted = workflow.replace("HEAD:refs/heads/badges", "HEAD:refs/heads/main");
    assert_eq!(
        badges_workflow_breaks(&planted),
        vec!["pushes somewhere other than the badges branch"]
    );
}

/// The workflows that write the `badges` branch, and the files there the
/// README's badges read.
fn badge_writers() -> [(&'static str, String); 2] {
    [
        ("badges.yml", workflow("badges.yml")),
        ("vulnhunter-badge.yml", workflow("vulnhunter-badge.yml")),
    ]
}

/// The files on the `badges` branch a README names in a badge's address.
fn badge_files(readme: &str) -> Vec<String> {
    let mark = "raw.githubusercontent.com%2Frypit%2Fsesh%2Fbadges%2F";
    readme
        .split(mark)
        .skip(1)
        .map(|rest| {
            rest.chars()
                .take_while(|c| c.is_ascii_alphanumeric() || *c == '.' || *c == '-')
                .collect()
        })
        .collect()
}

#[test]
fn every_badge_the_readme_reads_is_written_and_no_writer_drops_anothers() {
    // ADR 0090 d5: two workflows write the one branch. Each takes its
    // turn, keeps what the branch holds and replaces only its own files.
    for (name, text) in badge_writers() {
        assert!(
            text.contains("  group: badges-branch\n")
                && text.contains("cancel-in-progress: false\n"),
            "{name} doesn't take its turn at the branch"
        );
        assert!(
            text.contains(r#" ls-remote --exit-code --heads "$url" badges"#)
                && text.contains("git checkout -q FETCH_HEAD -- ."),
            "{name} doesn't keep the branch's other badges"
        );
    }
    let readme =
        std::fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join("../../README.md"))
            .unwrap();
    let mut files = badge_files(&readme);
    files.sort_unstable();
    assert_eq!(
        files,
        [
            "coverage.json",
            "evals.json",
            "features.json",
            "vulnhunter.json"
        ]
    );
    for file in &files {
        assert!(
            badge_writers()
                .iter()
                .any(|(_, text)| text.contains(&format!("> {file}\n"))),
            "no workflow writes {file}"
        );
    }
    // A badge whose file no workflow writes is found.
    let planted =
        "url=https%3A%2F%2Fraw.githubusercontent.com%2Frypit%2Fsesh%2Fbadges%2Fmade-up.json)](x)";
    assert_eq!(badge_files(planted), ["made-up.json"]);
    assert!(
        !badge_writers()
            .iter()
            .any(|(_, text)| text.contains("> made-up.json\n"))
    );
}

fn workflow_signal() -> String {
    workflow("security-fix-review.yml")
}

fn workflow_text_breaks_signal(workflow: &str) -> Vec<&'static str> {
    let mut found = vec![];
    if !workflow.contains("\npermissions: {}\n")
        || workflow
            .lines()
            .skip_while(|l| *l != "jobs:")
            .any(|l| l.trim_start().starts_with("permissions:"))
    {
        found.push("gives its token something");
    }
    if ["uses:", "secrets.", "github.token", "GITHUB_TOKEN"]
        .iter()
        .any(|s| workflow.contains(s))
    {
        found.push("reaches a secret, a token or an Action");
    }
    if !workflow.contains("pull_request_review:") {
        found.push("isn't the review's signal");
    }
    found
}

/// What is wrong with a security policy: it must send a report to the
/// repository's private advisories, and never ask for a public issue.
fn security_policy_breaks(policy: &str) -> Vec<&'static str> {
    let mut out = vec![];
    if !policy.contains("https://github.com/rypit/sesh/security/advisories/new") {
        out.push("has no private way to report");
    }
    if policy.contains("/issues/new") {
        out.push("asks for a public issue");
    }
    out
}

#[test]
fn a_vulnerability_is_reported_privately() {
    let file = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../SECURITY.md");
    let policy = std::fs::read_to_string(&file).expect("SECURITY.md");
    assert_eq!(security_policy_breaks(&policy), Vec::<&str>::new());
    let planted = policy.replace(
        "https://github.com/rypit/sesh/security/advisories/new",
        "https://github.com/rypit/sesh/issues/new",
    );
    assert_eq!(
        security_policy_breaks(&planted),
        vec!["has no private way to report", "asks for a public issue"]
    );
}

// ---------------------------------------------------------------------------
// The gateway's crates (specs/116, ADR 0110)
//
// The gateway is four kinds of crate: its core (`sesh-gateway-core`), one
// crate a feature (`crates/features/<id>`, `sesh-feature-<id>`), the list
// of features (`sesh-features`) and the program (`sesh-gateway`). The
// compiler keeps a feature from naming another only while the manifests
// say so; these checks read the manifests
// (specs/116-feature-crates/contracts/layout.md).

const CORE_CRATE: &str = "sesh-gateway-core";
const LIST_CRATE: &str = "sesh-features";
const PROGRAM_CRATE: &str = "sesh-gateway";
const FEATURE_CRATES: &str = "sesh-feature-";
/// The cargo feature that turns the core's test kit, or a feature's
/// seed, on.
const TEST_KIT: &str = "testing";

/// A crate's manifest: its folder under `crates/`, and what it says.
type Manifests = Vec<(String, toml::Table)>;

fn crates_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("..")
}

/// The folders of a folder, by name, sorted.
fn folders_of(dir: &Path) -> Vec<String> {
    let mut out: Vec<String> = std::fs::read_dir(dir)
        .map(|d| {
            d.flatten()
                .filter(|e| e.path().is_dir())
                .map(|e| e.file_name().to_string_lossy().into_owned())
                .collect()
        })
        .unwrap_or_default();
    out.sort();
    out
}

/// Every manifest under `crates/`: a crate's folder, and a feature's as
/// `features/<id>`.
fn manifests() -> Manifests {
    let root = crates_dir();
    let mut out = vec![];
    let mut dirs: Vec<String> = folders_of(&root);
    dirs.extend(
        folders_of(&root.join("features"))
            .into_iter()
            .map(|f| format!("features/{f}")),
    );
    for d in dirs {
        if let Ok(text) = std::fs::read_to_string(root.join(&d).join("Cargo.toml")) {
            let m = text
                .parse::<toml::Table>()
                .unwrap_or_else(|e| panic!("{d}/Cargo.toml: {e}"));
            out.push((d, m));
        }
    }
    out
}

fn planted_manifests(ms: &[(&str, &str)]) -> Manifests {
    ms.iter()
        .map(|(d, text)| (d.to_string(), text.parse::<toml::Table>().unwrap()))
        .collect()
}

fn package_of(m: &toml::Table) -> &str {
    m.get("package")
        .and_then(|p| p.get("name"))
        .and_then(|n| n.as_str())
        .unwrap_or("")
}

/// A manifest's dependencies in one kind of section (`dependencies`,
/// `dev-dependencies`, `build-dependencies`), the ones under a
/// `[target.….<section>]` too: each crate's name and the features the
/// line switches on.
fn deps_of(m: &toml::Table, section: &str) -> Vec<(String, Vec<String>)> {
    fn of(t: Option<&toml::Value>, out: &mut Vec<(String, Vec<String>)>) {
        let Some(t) = t.and_then(|t| t.as_table()) else {
            return;
        };
        for (name, v) in t {
            let features = v
                .get("features")
                .and_then(|f| f.as_array())
                .map(|f| {
                    f.iter()
                        .filter_map(|x| x.as_str())
                        .map(str::to_string)
                        .collect()
                })
                .unwrap_or_default();
            // A line may rename a crate (`package = "…"`).
            let name = v
                .get("package")
                .and_then(|p| p.as_str())
                .unwrap_or(name)
                .to_string();
            out.push((name, features));
        }
    }
    let mut out = vec![];
    of(m.get(section), &mut out);
    if let Some(targets) = m.get("target").and_then(|t| t.as_table()) {
        for t in targets.values() {
            of(t.get(section), &mut out);
        }
    }
    out
}

const SECTIONS: [&str; 3] = ["dependencies", "dev-dependencies", "build-dependencies"];

/// Where a feature's crate is built from more than the core
/// (contracts/layout.md).
fn feature_crate_breaks(ms: &Manifests) -> Vec<String> {
    let mut out = vec![];
    for (dir, m) in ms.iter().filter(|(d, _)| d.starts_with("features/")) {
        for section in ["dependencies", "build-dependencies"] {
            for (name, _) in deps_of(m, section) {
                if name.starts_with("sesh-") && name != CORE_CRATE && name != "sesh-core" {
                    out.push(format!("{dir} is built from {name}"));
                }
            }
        }
        for (name, features) in deps_of(m, "dev-dependencies") {
            if name == LIST_CRATE || name == PROGRAM_CRATE {
                out.push(format!("{dir}'s tests are built from {name}"));
            }
            // Another feature only for its declaration.
            if name.starts_with(FEATURE_CRATES) && !features.is_empty() {
                out.push(format!("{dir}'s tests switch {features:?} of {name} on"));
            }
        }
    }
    out
}

/// Where the core's crate is built from a feature, the list or the
/// program, its tests too.
fn core_crate_breaks(ms: &Manifests) -> Vec<String> {
    let mut out = vec![];
    for (dir, m) in ms.iter().filter(|(_, m)| package_of(m) == CORE_CRATE) {
        for section in SECTIONS {
            for (name, _) in deps_of(m, section) {
                if name.starts_with(FEATURE_CRATES) || name == LIST_CRATE || name == PROGRAM_CRATE {
                    out.push(format!("{dir} names {name} under [{section}]"));
                }
            }
        }
    }
    out
}

#[test]
fn a_feature_is_built_from_the_core_alone() {
    // specs/116 FR-003, FR-010: of sesh's own crates a feature's build
    // names the core (and the shared types); its tests may name another
    // feature for its declaration, never the list or the program.
    let ms = manifests();
    let features = ms.iter().filter(|(d, _)| d.starts_with("features/"));
    assert!(
        features.count() >= 20,
        "no feature crate under crates/features"
    );
    assert_eq!(feature_crate_breaks(&ms), Vec::<String>::new());

    let planted = planted_manifests(&[
        (
            "features/news",
            "[package]\nname = \"sesh-feature-news\"\n[dependencies]\nsesh-gateway-core.workspace = true\n\
             sesh-core.workspace = true\nserde.workspace = true\nsesh-feature-memory.workspace = true\n\
             [target.'cfg(unix)'.dependencies]\nsesh-features.workspace = true\n\
             [dev-dependencies]\nsesh-gateway-core = { workspace = true, features = [\"testing\"] }\n\
             sesh-feature-web.workspace = true\nsesh-gateway.workspace = true\n\
             sesh-feature-wiki = { workspace = true, features = [\"testing\"] }\n",
        ),
        (
            "features/web",
            "[package]\nname = \"sesh-feature-web\"\n[dependencies]\nsesh-gateway-core.workspace = true\n",
        ),
    ]);
    assert_eq!(
        feature_crate_breaks(&planted),
        vec![
            "features/news is built from sesh-feature-memory",
            "features/news is built from sesh-features",
            "features/news's tests switch [\"testing\"] of sesh-feature-wiki on",
            "features/news's tests are built from sesh-gateway",
        ]
    );
}

#[test]
fn the_core_is_built_from_no_feature() {
    // specs/116 FR-001, FR-009: in any build, its tests included.
    let ms = manifests();
    assert!(
        ms.iter().any(|(_, m)| package_of(m) == CORE_CRATE),
        "no crate named {CORE_CRATE}"
    );
    assert_eq!(core_crate_breaks(&ms), Vec::<String>::new());

    let planted = planted_manifests(&[(
        "sesh-gateway-core",
        "[package]\nname = \"sesh-gateway-core\"\n[dependencies]\nsesh-core.workspace = true\n\
         [dev-dependencies]\nsesh-feature-memory.workspace = true\nsesh-features.workspace = true\n\
         [build-dependencies]\nsesh-gateway.workspace = true\n",
    )]);
    assert_eq!(
        core_crate_breaks(&planted),
        vec![
            "sesh-gateway-core names sesh-feature-memory under [dev-dependencies]",
            "sesh-gateway-core names sesh-features under [dev-dependencies]",
            "sesh-gateway-core names sesh-gateway under [build-dependencies]",
        ]
    );
}

/// Where the test kit's switch is on outside a crate's tests, or not
/// wired as contracts/test-kit.md says.
fn test_kit_breaks(ms: &Manifests) -> Vec<String> {
    let mut out = vec![];
    let has_kit = |name: &str| name == CORE_CRATE || name.starts_with(FEATURE_CRATES);
    for (dir, m) in ms {
        for section in ["dependencies", "build-dependencies"] {
            for (name, features) in deps_of(m, section) {
                if has_kit(&name) && features.iter().any(|f| f == TEST_KIT) {
                    out.push(format!(
                        "{dir} switches {name}'s {TEST_KIT} on under [{section}]"
                    ));
                }
            }
        }
        let own = m.get("features").and_then(|f| f.as_table());
        let list = |key: &str| -> Vec<&str> {
            own.and_then(|f| f.get(key))
                .and_then(|v| v.as_array())
                .map(|a| a.iter().filter_map(|x| x.as_str()).collect())
                .unwrap_or_default()
        };
        if has_kit(package_of(m)) {
            if !list("default").is_empty() {
                out.push(format!("{dir} has default features"));
            }
            if own.is_none_or(|f| !f.contains_key(TEST_KIT)) {
                out.push(format!("{dir} has no {TEST_KIT} feature"));
            }
        }
        // A feature's own switch passes the core's on, and nothing else
        // of sesh's.
        if package_of(m).starts_with(FEATURE_CRATES)
            && own.is_some_and(|f| f.contains_key(TEST_KIT))
        {
            let on = list(TEST_KIT);
            if on != [format!("{CORE_CRATE}/{TEST_KIT}").as_str()] {
                out.push(format!("{dir}'s {TEST_KIT} turns {on:?} on"));
            }
        }
        // Any other feature of a crate that turns the kit on would be a
        // second way to it.
        if let Some(own) = own {
            for (key, v) in own {
                let turns_kit = v.as_array().is_some_and(|a| {
                    a.iter()
                        .filter_map(|x| x.as_str())
                        .any(|x| x.ends_with(&format!("/{TEST_KIT}")) || x == TEST_KIT)
                });
                if key != TEST_KIT && key != "default" && turns_kit {
                    out.push(format!("{dir}'s feature {key} turns {TEST_KIT} on"));
                }
            }
        }
    }
    // The list's tests walk every feature with its seed.
    if let Some((dir, m)) = ms.iter().find(|(_, m)| package_of(m) == LIST_CRATE) {
        let dev = deps_of(m, "dev-dependencies");
        for (name, _) in deps_of(m, "dependencies") {
            let on = dev
                .iter()
                .any(|(n, f)| *n == name && f.iter().any(|f| f == TEST_KIT));
            if has_kit(&name) && !on {
                out.push(format!("{dir}'s tests don't switch {name}'s {TEST_KIT} on"));
            }
        }
    }
    out
}

#[test]
fn the_test_kit_is_switched_on_only_for_tests() {
    // specs/116 FR-013, FR-014 (contracts/test-kit.md): the core's test
    // kit and a feature's seed are behind a cargo feature only
    // `[dev-dependencies]` switch on, so no program is built with them
    // (`make no-test-kit-in-the-program` asks cargo the same).
    let ms = manifests();
    assert!(
        ms.iter().any(|(_, m)| package_of(m) == LIST_CRATE),
        "no crate named {LIST_CRATE}"
    );
    assert_eq!(test_kit_breaks(&ms), Vec::<String>::new());

    let planted = planted_manifests(&[
        (
            "sesh-gateway-core",
            "[package]\nname = \"sesh-gateway-core\"\n[features]\ndefault = [\"testing\"]\ntesting = []\n",
        ),
        (
            "sesh-gateway",
            "[package]\nname = \"sesh-gateway\"\n[dependencies]\n\
             sesh-gateway-core = { workspace = true, features = [\"testing\"] }\n",
        ),
        (
            "features/news",
            "[package]\nname = \"sesh-feature-news\"\n[features]\ntesting = []\n\
             [dependencies]\nsesh-gateway-core.workspace = true\n",
        ),
        (
            "features/web",
            "[package]\nname = \"sesh-feature-web\"\n[features]\n\
             testing = [\"sesh-gateway-core/testing\"]\nextra = [\"testing\"]\n",
        ),
        ("features/wiki", "[package]\nname = \"sesh-feature-wiki\"\n"),
        (
            "sesh-features",
            "[package]\nname = \"sesh-features\"\n[dependencies]\nsesh-gateway-core.workspace = true\n\
             sesh-feature-news.workspace = true\nsesh-feature-web.workspace = true\n\
             [dev-dependencies]\nsesh-gateway-core = { workspace = true, features = [\"testing\"] }\n\
             sesh-feature-news = { workspace = true, features = [\"testing\"] }\n",
        ),
    ]);
    assert_eq!(
        test_kit_breaks(&planted),
        vec![
            "sesh-gateway-core has default features",
            "sesh-gateway switches sesh-gateway-core's testing on under [dependencies]",
            "features/news's testing turns [] on",
            "features/web's feature extra turns testing on",
            "features/wiki has no testing feature",
            "sesh-features's tests don't switch sesh-feature-web's testing on",
        ]
    );
}

/// A feature crate's package, from its folder (its feature's id).
fn feature_package(id: &str) -> String {
    format!("{FEATURE_CRATES}{}", id.replace('_', "-"))
}

/// Where the folders under `crates/features/`, the workspace, the list's
/// manifest and the list itself don't name the same features. `list` is
/// the list's source before its tests; `lib_of` gives a crate's
/// `src/lib.rs` by its folder under `crates/`.
fn listing_breaks(
    folders: &[String],
    workspace: &toml::Table,
    ms: &Manifests,
    list: &str,
    lib_of: &dyn Fn(&str) -> Option<String>,
) -> Vec<String> {
    let mut out = vec![];
    let want: Vec<String> = folders.iter().map(|f| feature_package(f)).collect();
    // Each folder is a crate named for it, with unsafe code forbidden.
    for id in folders {
        let dir = format!("features/{id}");
        if !sesh_core::valid_feature_id(id) {
            out.push(format!("{dir} is not a feature's id"));
        }
        match ms.iter().find(|(d, _)| *d == dir) {
            None => out.push(format!("{dir} has no manifest")),
            Some((_, m)) if package_of(m) != feature_package(id) => {
                out.push(format!("{dir} is named {}", package_of(m)))
            }
            Some(_) => {}
        }
    }
    let mut roots: Vec<String> = folders.iter().map(|f| format!("features/{f}")).collect();
    roots.extend(
        ms.iter()
            .filter(|(_, m)| [CORE_CRATE, LIST_CRATE, PROGRAM_CRATE].contains(&package_of(m)))
            .map(|(d, _)| d.clone()),
    );
    for dir in roots {
        if !lib_of(&dir).is_some_and(|lib| lib.contains("\n#![forbid(unsafe_code)]\n")) {
            out.push(format!("{dir}/src/lib.rs doesn't forbid unsafe code"));
        }
    }
    // The workspace's lines.
    let lines = workspace
        .get("workspace")
        .and_then(|w| w.get("dependencies"))
        .and_then(|d| d.as_table());
    let mut in_workspace: Vec<String> = lines
        .map(|t| {
            t.keys()
                .filter(|k| k.starts_with(FEATURE_CRATES))
                .cloned()
                .collect()
        })
        .unwrap_or_default();
    in_workspace.sort();
    for id in folders {
        let path = lines
            .and_then(|t| t.get(&feature_package(id)))
            .and_then(|l| l.get("path"))
            .and_then(|p| p.as_str());
        if path != Some(&format!("crates/features/{id}")) {
            out.push(format!(
                "the workspace has no line for crates/features/{id}"
            ));
        }
    }
    for name in &in_workspace {
        if !want.contains(name) {
            out.push(format!("the workspace names {name}, which has no folder"));
        }
    }
    // The list's manifest and the list.
    let listed: Vec<String> = ms
        .iter()
        .find(|(_, m)| package_of(m) == LIST_CRATE)
        .map(|(_, m)| deps_of(m, "dependencies"))
        .unwrap_or_default()
        .into_iter()
        .map(|(n, _)| n)
        .filter(|n| n.starts_with(FEATURE_CRATES))
        .collect();
    for (id, name) in folders.iter().zip(&want) {
        if !listed.contains(name) {
            out.push(format!("{LIST_CRATE} is not built from {name}"));
        }
        let times = list.matches(&format!("&sesh_feature_{id}::")).count();
        if times != 1 {
            out.push(format!("{LIST_CRATE} lists {id} {times} times"));
        }
    }
    for name in &listed {
        if !want.contains(name) {
            out.push(format!(
                "{LIST_CRATE} is built from {name}, which has no folder"
            ));
        }
    }
    out
}

#[test]
fn the_folders_the_workspace_and_the_list_name_the_same_features() {
    // specs/116 FR-002, FR-004, FR-007, FR-025: a feature is its folder
    // under `crates/features/`, one line in the workspace and its lines
    // in the list's crate; removing one is deleting them.
    let root = crates_dir();
    let folders = folders_of(&root.join("features"));
    assert!(folders.len() >= 20, "no feature under crates/features");
    let workspace = std::fs::read_to_string(root.join("../Cargo.toml"))
        .unwrap()
        .parse::<toml::Table>()
        .unwrap();
    let lib_of = |dir: &str| std::fs::read_to_string(root.join(dir).join("src/lib.rs")).ok();
    let list = lib_of(LIST_CRATE).unwrap_or_default();
    assert_eq!(
        listing_breaks(
            &folders,
            &workspace,
            &manifests(),
            before_tests(&list),
            &lib_of
        ),
        Vec::<String>::new()
    );

    let planted = planted_manifests(&[
        ("features/news", "[package]\nname = \"sesh-feature-news\"\n"),
        (
            "features/google_mail",
            "[package]\nname = \"sesh-feature-mail\"\n",
        ),
        (
            "sesh-features",
            "[package]\nname = \"sesh-features\"\n[dependencies]\nsesh-feature-news.workspace = true\n\
             sesh-feature-gone.workspace = true\n",
        ),
    ]);
    let workspace = "[workspace.dependencies]\n\
                     sesh-feature-news = { path = \"crates/features/news\" }\n\
                     sesh-feature-old = { path = \"crates/features/old\" }\n"
        .parse::<toml::Table>()
        .unwrap();
    let folders = vec![
        "Wiki".to_string(),
        "google_mail".to_string(),
        "news".to_string(),
    ];
    let lib_of = |dir: &str| match dir {
        "features/news" => Some("//! News.\n\n#![forbid(unsafe_code)]\n".to_string()),
        "sesh-features" => Some("//! The list.\n\n#![forbid(unsafe_code)]\n".to_string()),
        _ => Some("//! Nothing forbidden.\n".to_string()),
    };
    assert_eq!(
        listing_breaks(
            &folders,
            &workspace,
            &planted,
            "static REGISTRY: &[&Feature] = &[&sesh_feature_news::NEWS, &sesh_feature_news::NEWS];",
            &lib_of
        ),
        vec![
            "features/Wiki is not a feature's id",
            "features/Wiki has no manifest",
            "features/google_mail is named sesh-feature-mail",
            "features/Wiki/src/lib.rs doesn't forbid unsafe code",
            "features/google_mail/src/lib.rs doesn't forbid unsafe code",
            "the workspace has no line for crates/features/Wiki",
            "the workspace has no line for crates/features/google_mail",
            "the workspace names sesh-feature-old, which has no folder",
            "sesh-features is not built from sesh-feature-Wiki",
            "sesh-features lists Wiki 0 times",
            "sesh-features is not built from sesh-feature-google-mail",
            "sesh-features lists google_mail 0 times",
            "sesh-features lists news 2 times",
            "sesh-features is built from sesh-feature-gone, which has no folder",
        ]
    );
}

/// Where the gateway's source is, and the short name each place's files
/// go by in these checks (specs/116 contracts/short-names.md): the core
/// crate's as `core/…`, a feature crate's as `features/<id>/…`, the
/// list's as `features/…`, the program's by its own name.
fn gateway_places() -> Vec<(PathBuf, String)> {
    let root = crates_dir();
    let mut out = vec![(root.join(CORE_CRATE).join("src"), "core/".to_string())];
    for id in folders_of(&root.join("features")) {
        out.push((
            root.join("features").join(&id).join("src"),
            format!("features/{id}/"),
        ));
    }
    out.push((root.join(LIST_CRATE).join("src"), "features/".to_string()));
    out.push((root.join(PROGRAM_CRATE).join("src"), String::new()));
    out
}

/// A file of the gateway's that is test code throughout, by its short
/// name: a file of tests, the core's test kit, the list's tests over
/// every feature.
fn test_code(name: &str) -> bool {
    name.ends_with("tests.rs")
        || name.starts_with("core/testing/")
        || name.starts_with("features/together/")
}

#[test]
fn the_checks_read_every_file_of_the_gateway() {
    // specs/116 FR-024: a check that read the gateway's source reads all
    // of it in its new places; a file can't fall out of a check's view
    // by moving.
    fn walk(dir: &Path, out: &mut Vec<PathBuf>) {
        for e in std::fs::read_dir(dir).into_iter().flatten().flatten() {
            let p = e.path();
            if p.is_dir() {
                walk(&p, out);
            } else if p.extension().is_some_and(|x| x == "rs") {
                out.push(p);
            }
        }
    }
    let mut all = vec![];
    for (dir, prefix) in gateway_places() {
        let mut files = vec![];
        walk(&dir, &mut files);
        assert!(!files.is_empty(), "no source under {}", dir.display());
        for f in files {
            let rest = f.strip_prefix(&dir).unwrap().display().to_string();
            all.push(format!("{prefix}{rest}"));
        }
    }
    all.sort();
    for (what, read) in [
        ("sources", sources("sesh-gateway")),
        ("sources_to_tests", sources_to_tests("sesh-gateway")),
    ] {
        let mut read: Vec<String> = read.into_iter().map(|(f, _)| f).collect();
        read.sort();
        let want: Vec<String> = all.iter().filter(|f| !test_code(f)).cloned().collect();
        assert_eq!(read, want, "{what}");
        for must in [
            "core/lib.rs",
            "features/lib.rs",
            "main.rs",
            "core/kernel/mod.rs",
        ] {
            assert!(read.iter().any(|f| f == must), "{what} reads no {must}");
        }
        for id in folders_of(&crates_dir().join("features")) {
            let lib = format!("features/{id}/lib.rs");
            assert!(read.contains(&lib), "{what} reads no {lib}");
        }
    }
    assert!(test_code("features/memory/tests.rs") && test_code("core/testing/world.rs"));
    assert!(test_code("features/together/cards.rs"));
    assert!(!test_code("features/memory/seed.rs") && !test_code("features/lib.rs"));
}

/// What is wrong with `make setup` (specs/125, contracts/make-setup.md):
/// one stamp, then the images and the command built with it, then the
/// command just installed runs its setup, in that order.
fn make_setup_breaks(makefile: &str) -> Vec<String> {
    let mut found = vec![];
    if !makefile
        .lines()
        .any(|l| l.starts_with(".PHONY:") && l.split_whitespace().any(|w| w == "setup"))
    {
        found.push("setup isn't phony".to_string());
    }
    if !makefile.contains("setup: STAMP := $(shell scripts/build-stamp.sh)\n") {
        found.push("the stamp isn't computed once".into());
    }
    let recipe: Vec<&str> = makefile
        .split("\nsetup:\n")
        .nth(1)
        .unwrap_or("")
        .lines()
        .take_while(|l| l.starts_with('\t'))
        .map(str::trim)
        .collect();
    let want = [
        "SESH_BUILD=\"$(STAMP)\" scripts/dev-images.sh",
        "SESH_BUILD=\"$(STAMP)\" cargo install --locked --force --path crates/sesh-cli",
        "\"$(SESH_BIN)\" setup$(if $(STUB), --stub)",
    ];
    if recipe != want {
        found.push(format!("setup's steps are {recipe:?}"));
    }
    if !makefile.contains("SESH_BIN ?= $(or $(CARGO_HOME),$(HOME)/.cargo)/bin/sesh\n") {
        found.push("setup doesn't run the command it installed".into());
    }
    found
}

#[test]
fn make_setup_builds_everything_with_one_stamp_then_sets_up() {
    let file = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../Makefile");
    let makefile = std::fs::read_to_string(&file).expect("the Makefile");
    assert!(
        make_setup_breaks(&makefile).is_empty(),
        "{:#?}",
        make_setup_breaks(&makefile)
    );
    // It fails on each planted.
    let planted = makefile.replacen(" setup ", " ", 1);
    assert_eq!(make_setup_breaks(&planted), ["setup isn't phony"]);
    let planted = makefile.replace("setup: STAMP :=", "setup: STAMP =");
    assert_eq!(
        make_setup_breaks(&planted),
        ["the stamp isn't computed once"]
    );
    let planted = makefile.replace(
        "\tSESH_BUILD=\"$(STAMP)\" scripts/dev-images.sh\n",
        "\tscripts/dev-images.sh\n",
    );
    assert_eq!(make_setup_breaks(&planted).len(), 1);
    let planted = makefile.replace("\t\"$(SESH_BIN)\" setup", "\tsesh setup");
    assert_eq!(make_setup_breaks(&planted).len(), 1);
}

/// The build steps of sesh's own images in the CI workflow that don't
/// label the image with the job's stamp (specs/125, research R6).
fn unlabelled_images(ci: &str) -> Vec<String> {
    let own = [
        "sesh-stub-llm:dev",
        "sesh-gateway:dev",
        "sesh-executor:dev",
        "sesh-runtime:dev",
        "sesh-converter:dev",
        "sesh-browser:dev",
    ];
    let mut found = vec![];
    for step in ci.split("      - name: ").skip(1) {
        let Some(tag) = step
            .lines()
            .find_map(|l| l.trim().strip_prefix("tags: "))
            .filter(|t| own.contains(t))
        else {
            continue;
        };
        if !step.contains("docker/build-push-action@")
            || !step
                .contains("\n          labels: org.sesh.build=${{ steps.stamp.outputs.stamp }}\n")
        {
            found.push(tag.to_string());
        }
    }
    for job in ["\n  images:\n", "\n  images-extra:\n"] {
        let body = ci.split(job).nth(1).unwrap_or("");
        let body = body.split("\n\n  ").next().unwrap_or(body);
        let stamp =
            body.find("run: echo \"stamp=$(scripts/build-stamp.sh)\" >> \"$GITHUB_OUTPUT\"");
        let first_write = ["Compile the binaries", "docker/build-push-action@"]
            .iter()
            .filter_map(|w| body.find(w))
            .min();
        if stamp.is_none() || stamp > first_write {
            found.push(format!("{} has no stamp before its builds", job.trim()));
        }
    }
    found
}

#[test]
fn ci_labels_each_of_seshs_images_with_its_build() {
    let file = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../.github/workflows/ci.yml");
    let ci = std::fs::read_to_string(&file).expect("the ci workflow");
    assert!(
        unlabelled_images(&ci).is_empty(),
        "{:#?}",
        unlabelled_images(&ci)
    );
    let label = "          labels: org.sesh.build=${{ steps.stamp.outputs.stamp }}\n";
    let planted = ci.replacen(label, "", 1);
    assert_eq!(unlabelled_images(&planted), ["sesh-stub-llm:dev"]);
    let planted = ci.replace(
        "          tags: sesh-browser:dev\n          labels: org.sesh.build=${{ steps.stamp.outputs.stamp }}\n",
        "          tags: sesh-browser:dev\n",
    );
    assert_eq!(unlabelled_images(&planted), ["sesh-browser:dev"]);
    let planted = ci.replacen(
        "run: echo \"stamp=$(scripts/build-stamp.sh)\"",
        "run: echo \"stamp=x\"",
        1,
    );
    assert_eq!(
        unlabelled_images(&planted),
        ["images: has no stamp before its builds"]
    );
}

// ---------------------------------------------------------------------------
// The chat app (specs/123 T037, ADR 0117)

/// Where sesh's sources are, from the repository's root: every file under
/// each folder (a `target/` or `node_modules/` left out), or the file.
const SOURCE_PLACES: &[&str] = &[
    "crates", "runtime", "app", "deploy", "executor", "scripts", ".github", "Makefile",
];

/// What the chat sesh replaced is called, in lower case: the one word is
/// in each way of writing it (`open-webui`, `openwebui`, `open webui`).
const OLD_CHAT: &str = "webui";

/// What may still name it, each with why: a file or folder (from the
/// root) and what in it may: `""` the whole of it, `fn …` that test's
/// body, any other text a line holding it.
const OLD_CHAT_ALLOWED: &[(&str, &str)] = &[
    // This check names what it looks for.
    ("crates/sesh-cli/tests/principles.rs", ""),
    // The test that proves its services, cache, database and networks
    // are gone (specs/123 FR-001).
    (
        "crates/sesh-core/src/layout.rs",
        "fn open_webui_is_gone_and_the_chat_app_reaches_only_the_chat_listener",
    ),
    // The test that proves its settings are unknown keys, with no alias
    // (ADR 0043 d30).
    (
        "crates/sesh-core/src/lib.rs",
        "fn open_webuis_settings_are_unknown_keys",
    ),
    // llama.cpp's own flag, turning off its own page.
    ("deploy/inference/start.sh", "--no-webui"),
];

/// Each line of `text` (the file `file`, from the root) that names the
/// old chat and `allowed` doesn't let, as `file:line`.
fn old_chat_named(file: &str, text: &str, allowed: &[(&str, &str)]) -> Vec<String> {
    let lets: Vec<&str> = allowed
        .iter()
        .filter(|(at, _)| file == *at || (at.ends_with('/') && file.starts_with(at)))
        .map(|(_, what)| *what)
        .collect();
    if lets.contains(&"") {
        return vec![];
    }
    let mut out = vec![];
    // The closing line of an allowed test whose body we are in.
    let mut inside: Option<String> = None;
    for (i, line) in text.lines().enumerate() {
        if let Some(end) = &inside {
            if line == end {
                inside = None;
            }
            continue;
        }
        if lets
            .iter()
            .any(|w| w.starts_with("fn ") && line.contains(&format!("{w}(")))
        {
            let indent = &line[..line.len() - line.trim_start().len()];
            inside = Some(format!("{indent}}}"));
            continue;
        }
        if !line.to_lowercase().contains(OLD_CHAT) {
            continue;
        }
        if lets
            .iter()
            .any(|w| !w.starts_with("fn ") && line.contains(w))
        {
            continue;
        }
        out.push(format!("{file}:{}", i + 1));
    }
    out
}

#[test]
fn no_source_names_the_chat_sesh_replaced() {
    // specs/123 T037 (ADR 0117): sesh has its own chat app; nothing says
    // the chat it replaced is still there.
    fn walk(root: &Path, p: &Path, out: &mut Vec<(String, String)>) {
        if p.is_dir() {
            let name = p.file_name().unwrap_or_default();
            if name == "target" || name == "node_modules" {
                return;
            }
            let mut entries: Vec<PathBuf> = std::fs::read_dir(p)
                .unwrap()
                .flatten()
                .map(|e| e.path())
                .collect();
            entries.sort();
            for e in entries {
                walk(root, &e, out);
            }
        } else if p.is_file() {
            let file = p.strip_prefix(root).unwrap().display().to_string();
            let text = String::from_utf8_lossy(&std::fs::read(p).unwrap()).into_owned();
            out.push((file, text));
        }
    }
    let root = crates_dir().join("..");
    let mut files = vec![];
    for place in SOURCE_PLACES {
        let p = root.join(place);
        assert!(p.exists(), "no {place}");
        walk(&root, &p, &mut files);
    }
    assert!(files.iter().any(|(f, _)| f == "app/index.html"));
    assert!(
        files
            .iter()
            .any(|(f, _)| f == "crates/sesh-core/src/layout.rs")
    );
    let named: Vec<String> = files
        .iter()
        .flat_map(|(f, t)| old_chat_named(f, t, OLD_CHAT_ALLOWED))
        .collect();
    assert_eq!(named, Vec::<String>::new());
}

#[test]
fn naming_the_old_chat_is_found_outside_what_is_allowed() {
    let allowed: &[(&str, &str)] = &[
        ("a/whole.rs", ""),
        ("a/dir/", ""),
        ("a/flag.sh", "--no-webui"),
        ("a/test.rs", "fn it_is_gone"),
    ];
    for (file, text) in [
        ("a/x.rs", "// talks to Open WebUI"),
        ("a/x.rs", "http://open-webui:8080"),
        ("a/x.rs", "OPENWEBUI_KEY"),
        ("a/x.js", "// the Open\n// WebUI page"),
        ("a/flag.sh", "--webui"),
    ] {
        assert!(
            !old_chat_named(file, text, allowed).is_empty(),
            "{file}: {text}"
        );
    }
    assert_eq!(
        old_chat_named("a/x.rs", "fine\n// Open WebUI\n", allowed),
        ["a/x.rs:2"]
    );
    let test = "    fn it_is_gone() {\n        \"open-webui\";\n    }\n    // webui\n";
    assert_eq!(old_chat_named("a/test.rs", test, allowed), ["a/test.rs:4"]);
    for (file, text) in [
        ("a/whole.rs", "Open WebUI"),
        ("a/dir/b.rs", "Open WebUI"),
        ("a/flag.sh", "llama --no-webui"),
        ("a/x.rs", "the chat app"),
    ] {
        assert!(
            old_chat_named(file, text, allowed).is_empty(),
            "{file}: {text}"
        );
    }
}

// ---------------------------------------------------------------------------
// Every time keeps its zone (specs/124 research R2, R14; ADR 0118)

/// A column that holds a moment: a `timestamptz`, or whole seconds under
/// a time's name.
fn is_time(name: &str, ty: &str) -> bool {
    ty == "timestamptz"
        || (ty == "bigint"
            && (name.ends_with("_at")
                || name.ends_with("_until")
                || matches!(name, "at" | "taken" | "zone_set" | "made")
                || name.starts_with("expires")))
}

/// Each `CREATE TABLE` in `sql`, as (table, [(column, type)]).
fn sql_tables(sql: &str) -> Vec<(String, Vec<(String, String)>)> {
    let mut out = vec![];
    let mut rest = sql;
    while let Some(i) = rest.find("CREATE TABLE ") {
        rest = &rest[i + "CREATE TABLE ".len()..];
        let head = rest.trim_start_matches("IF NOT EXISTS ");
        let name: String = head
            .chars()
            .take_while(|c| c.is_ascii_alphanumeric() || *c == '_')
            .collect();
        let Some(open) = head.find('(') else { break };
        // The table's body: up to its closing `);` at the start of a line.
        let body_start = &head[open + 1..];
        let end = body_start.find("\n);").unwrap_or(body_start.len());
        let mut cols = vec![];
        for line in body_start[..end].lines() {
            let line = line.split("--").next().unwrap_or("").trim();
            let mut words = line.split_whitespace();
            let (Some(col), Some(ty)) = (words.next(), words.next()) else {
                continue;
            };
            if col
                .chars()
                .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_')
                && !matches!(
                    col,
                    "primary" | "unique" | "check" | "foreign" | "constraint"
                )
            {
                cols.push((col.to_string(), ty.trim_end_matches(',').to_lowercase()));
            }
        }
        out.push((name, cols));
        rest = &body_start[end..];
    }
    out
}

/// Time columns with no `_zone` beside them, as `file: table.column`.
fn zoneless_times(files: &[(String, String)]) -> Vec<String> {
    let mut out = vec![];
    for (file, sql) in files {
        for (table, cols) in sql_tables(sql) {
            for (col, ty) in &cols {
                if is_time(col, ty) && !cols.iter().any(|(c, _)| *c == format!("{col}_zone")) {
                    out.push(format!("{file}: {table}.{col}"));
                }
            }
        }
    }
    out
}

/// Every schema sesh applies: the core's, each feature's, and the
/// bootstrap's.
fn schema_files() -> Vec<(String, String)> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("..").join("..");
    let mut files = vec![];
    let core =
        std::fs::read_to_string(root.join("crates/sesh-gateway-core/src/tables.rs")).unwrap();
    files.push(("core/tables.rs".to_string(), core));
    files.push((
        "deploy/postgres/gateway.sql".to_string(),
        std::fs::read_to_string(root.join("deploy/postgres/gateway.sql")).unwrap(),
    ));
    for e in std::fs::read_dir(root.join("crates/features"))
        .unwrap()
        .flatten()
    {
        let p = e.path().join("src/schema.sql");
        if let Ok(sql) = std::fs::read_to_string(&p) {
            files.push((
                format!("features/{}/schema.sql", e.file_name().to_string_lossy()),
                sql,
            ));
        }
    }
    files
}

#[test]
fn every_time_keeps_its_zone() {
    let files = schema_files();
    assert!(files.len() > 5, "the schemas were not found");
    let bad = zoneless_times(&files);
    assert!(
        bad.is_empty(),
        "times with no zone beside them (specs/124 FR-025): {bad:#?}"
    );
    // The core fills each zone: its function, its trigger on the audit
    // log, and the trigger every owner's table gets with its policy.
    let core = &files[0].1;
    assert!(core.contains("FUNCTION sesh_times_zone()"));
    assert!(core.contains("ON audit\n  FOR EACH ROW EXECUTE FUNCTION sesh_times_zone()"));
    let data = std::fs::read_to_string(
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../sesh-gateway-core/src/data.rs"),
    )
    .unwrap();
    assert!(
        data.contains("EXECUTE FUNCTION sesh_times_zone()"),
        "owner_policy_sql no longer puts the zone's trigger on an owner's table"
    );
    // The check catches a time with no zone.
    let planted = vec![(
        "x.sql".to_string(),
        "CREATE TABLE t (\n  owner text,\n  made_at bigint NOT NULL,\n  seen timestamptz\n);"
            .to_string(),
    )];
    assert_eq!(
        zoneless_times(&planted),
        ["x.sql: t.made_at", "x.sql: t.seen"]
    );
    let fine = vec![(
        "x.sql".to_string(),
        "CREATE TABLE t (\n  made_at bigint,\n  made_at_zone text\n);".to_string(),
    )];
    assert!(zoneless_times(&fine).is_empty());
}

/// Where a person's location or zone is read or written outside
/// `core/whereabouts.rs`, which alone holds its SQL (with the schema's own
/// `sesh_enter`, `core/tables.rs`); changed only from the
/// page's routes (`core/relay/`) and the operator's (`core/commands.rs`);
/// and `cx.whereabouts()` read only by a feature that declares
/// `location: true` (specs/124 FR-033, FR-034).
fn whereabouts_elsewhere(srcs: &Sources) -> Vec<String> {
    const SQL: &[&str] = &[
        "FROM whereabouts",
        "INTO whereabouts",
        "UPDATE whereabouts",
        "JOIN whereabouts",
        "DELETE FROM whereabouts",
    ];
    const CHANGES: &[&str] = &[
        ".page_zone(",
        ".operator_zone(",
        ".keep_location(",
        ".clear_location(",
        ".location_on(",
    ];
    let mut out = vec![];
    for (file, code) in srcs {
        if file == "core/whereabouts.rs" || file == "core/tables.rs" {
            continue;
        }
        for s in SQL {
            if code.contains(s) {
                out.push(format!("`{s}` in the gateway's {file}"));
            }
        }
        if !(file.starts_with("core/relay/") || file == "core/commands.rs") {
            for c in CHANGES {
                if code.contains(c) {
                    out.push(format!("`{c}` in the gateway's {file}"));
                }
            }
        }
        if let Some(rest) = file.strip_prefix("features/") {
            let id = rest.split('/').next().unwrap_or("");
            if code.contains("cx.whereabouts()") {
                let declared = srcs.iter().any(|(f, c)| {
                    f == &format!("features/{id}/lib.rs") && squeezed(c).contains("location:true")
                });
                if !declared {
                    out.push(format!(
                        "the gateway's {file} reads the location but {id} doesn't declare it"
                    ));
                }
            }
        }
    }
    out
}

#[test]
fn a_location_is_its_owners_alone() {
    let srcs = sources(PROGRAM_CRATE);
    let bad = whereabouts_elsewhere(&srcs);
    assert!(bad.is_empty(), "{bad:#?}");
    // The check catches each kind.
    let planted: Sources = vec![
        (
            "core/notify.rs".into(),
            "q(\"SELECT lat FROM whereabouts\")".into(),
        ),
        (
            "core/runs/x.rs".into(),
            "k.keep_location(o, 1.0, 2.0, 3.0)".into(),
        ),
        ("features/news/x.rs".into(), "cx.whereabouts().await".into()),
        (
            "features/news/lib.rs".into(),
            "reaches: Reaches { ..NONE }".into(),
        ),
    ];
    assert_eq!(whereabouts_elsewhere(&planted).len(), 3);
}
