//! What `sesh up` writes for Compose: the files it ships, the generated
//! per-agent overlay, the gateway's settings, and each agent runtime's
//! files.

use super::*;

pub const COMPOSE_YAML: &str = include_str!("../../../../deploy/compose.yaml");

/// The Postgres image the stack runs, pinned by digest: backups use it
/// for their throwaway containers too (it has `tar`, and is already here).
pub fn postgres_image() -> String {
    let mut lines = COMPOSE_YAML.lines().skip_while(|l| *l != "  postgres:");
    lines
        .find_map(|l| l.trim().strip_prefix("image: "))
        .unwrap_or_default()
        .to_string()
}
pub const COMPOSE_STUB_YAML: &str = include_str!("../../../../deploy/compose.stub.yaml");
pub const COMPOSE_RELAX_YAML: &str = include_str!("../../../../deploy/compose.relax.yaml");

/// Where a testing relaxation is applied (specs/013 research.md R8).
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Place {
    /// `deploy/compose.relax.yaml`.
    ComposeRelax,
    /// [`relax`], on the gateway's settings.
    Relax,
}

/// Every setting stub mode relaxes for testing, with the protection it
/// weakens. `SESH_STUB_STRICT=1` applies none of them.
pub const TEST_RELAXATIONS: &[(&str, Place, &str)] = &[
    (
        "feeds-out",
        Place::ComposeRelax,
        "Miniflux's proxy's refusal of private addresses (ADR 0009, specs/073): it opens the fake publisher too",
    ),
    (
        "SESH_GATEWAY_TEST_FEATURES",
        Place::ComposeRelax,
        "the gateway's refusal of the test-only features, and of the eval's test routes (`/admin/test/chat`, and for a job's sittings `/admin/test/run` and `/admin/test/clock`; ADR 0043 d32, ADR 0089)",
    ),
    (
        "egress_allow",
        Place::Relax,
        "the browser egress proxy's refusal of private addresses (ADR 0013)",
    ),
    (
        "http_login",
        Place::Relax,
        "the browser feature's refusal to fill a stored login over plain http",
    ),
    (
        "private_feeds",
        Place::Relax,
        "the news feature's refusal of feeds on private addresses (specs/020 R2)",
    ),
    (
        "wait_secs",
        Place::Relax,
        "nothing: tests wait less for a takeover to time out",
    ),
    (
        "approval_wait_secs",
        Place::Relax,
        "nothing: a tool call's reply waits less for the person (specs/021)",
    ),
];

/// `SESH_STUB_STRICT=1`: stub mode with the household's protections, so
/// they're tested too (`production_stack`).
pub fn strict() -> bool {
    std::env::var("SESH_STUB_STRICT").is_ok_and(|v| v == "1")
}

/// The gateway's testing relaxations (`TEST_RELAXATIONS`, `Place::Relax`).
pub fn relax(g: &mut GatewaySettings) {
    // The stub's fake sites are on a private address (specs/010 R8).
    g.browser.egress_allow = STUB_SITES.iter().map(|s| s.to_string()).collect();
    // The stub's fake sites are plain http: a setting of the browser
    // feature's own.
    g.features
        .entry("browser".into())
        .or_insert_with(|| serde_json::json!({}))["http_login"] = serde_json::json!(1);
    // Tests wait for a takeover to time out; the household keeps 60 s.
    g.browser.wait_secs = 5;
    // The stub's fake feeds are on a private address (specs/020 R2): a
    // setting of the news feature's own.
    g.features
        .entry("news".into())
        .or_insert_with(|| serde_json::json!({}))["private_feeds"] = serde_json::json!(1);
    // Tests that approve after the reply wait less for it; the household
    // keeps 60 s (specs/021).
    g.approval_wait_secs = 5;
}

pub const SEARXNG_SETTINGS: &str = include_str!("../../../../deploy/searxng/settings.yml");

/// SearXNG's settings for `engines`: the shipped file with the lines
/// between its `# engines:` markers written from them, keeping only those
/// engines and turning each on, even one SearXNG ships disabled or
/// inactive (threat model F32). The names are checked against the pinned
/// image's list (`Config::validate`); each is written as a JSON string,
/// which YAML reads as the same string.
pub fn searxng_settings(engines: &[String]) -> String {
    let quoted: Vec<String> = engines
        .iter()
        .map(|e| serde_json::Value::String(e.clone()).to_string())
        .collect();
    let mut block = String::from("use_default_settings:\n  engines:\n    keep_only:\n");
    for q in &quoted {
        block.push_str(&format!("      - {q}\n"));
    }
    block.push_str("engines:\n");
    for q in &quoted {
        block.push_str(&format!(
            "  - name: {q}\n    disabled: false\n    inactive: false\n"
        ));
    }
    let (head, rest) = SEARXNG_SETTINGS
        .split_once("# engines: begin\n")
        .expect("the settings' begin marker");
    let (_, tail) = rest
        .split_once("# engines: end\n")
        .expect("the settings' end marker");
    format!("{head}# engines: begin\n{block}# engines: end\n{tail}")
}
/// The browser's seccomp profile (specs/010 research.md R3): Docker's
/// default (moby v28.3.3) plus one rule letting Chromium build its own
/// sandbox (user namespaces and chroot) without any capability.
pub const BROWSER_SECCOMP: &str = include_str!("../../../../deploy/browser/seccomp.json");

pub(super) const KIWIX_IMAGE: &str = "ghcr.io/kiwix/kiwix-serve:3.8.2@sha256:e478554a9920412eeb5ce1d73f24e4b28445ebed233187cdd03c623c32be46a5";

/// The stub's fake web sites (specs/010 R8), as network aliases of the stub.
pub const STUB_SITES: [&str; 3] = ["fake-news.test", "fake-bank.test", "fake-shop.test"];

/// Where the stub serves the fake upstreams (stub mode only).
pub(super) const STUB_UPSTREAM: &str = "http://stub-llm:8000";

/// The outside services the gateway's features reach at one address that
/// the stub's (and the eval's) fakes stand in for, by component: the
/// gateway refuses an address for one no feature declares (specs/037).
pub const FAKED_SERVICES: &[&str] = &[
    "searxng",
    "kiwix",
    "open-meteo",
    "nominatim",
    // specs/098: nor FOSSGIS's OSRM.
    "osrm",
    // specs/039: a test stack reaches no Google. The Calendar server and
    // the authority a person's grant is made at are the stub's.
    "google-calendar",
    "google-oauth",
    // specs/040: nor Google's Drive and Docs servers.
    "google-drive",
    "google-docs",
    // specs/041: nor Gmail's.
    "google-mail",
    // specs/043: nor its People API.
    "google-contacts",
    // specs/045: nor its Sheets server.
    "google-sheets",
    // specs/046: nor its Slides server.
    "google-slides",
];

pub(super) fn has_zim_files(dir: &Path) -> bool {
    std::fs::read_dir(dir.join("kiwix"))
        .map(|rd| {
            rd.flatten()
                .any(|e| e.path().extension().is_some_and(|x| x == "zim"))
        })
        .unwrap_or(false)
}

/// The Docker bridge option that gives an internal network no address on
/// the host's side (specs/054, ADR 0052; Docker Engine 28+).
pub const ISOLATED: &str = "com.docker.network.bridge.gateway_mode_ipv4: isolated";

/// An internal network as the generated overlay defines it: no route out,
/// and no address of the host's to reach (specs/054).
pub fn internal_network(name: &str) -> String {
    format!("  {name}:\n    internal: true\n    driver_opts:\n      {ISOLATED}\n")
}

/// The per-agent overlay: one executor and one internal network for each
/// agent granted scripts (specs/038), both joined by the gateway; plus
/// Kiwix when ZIM files exist. Pure.
pub fn generated_overlay(agents: &AgentsFile, kiwix: bool) -> String {
    let mut services = String::new();
    let mut networks = String::new();
    let mut gateway_nets = Vec::new();
    let mut volumes = String::new();
    let mut litellm_nets = vec![];
    let mut urls = vec!["http://litellm:4000/v1".to_string()];
    let mut keys = vec![format!("${{{}:-pending}}", secrets::WEBUI_ROUTER_KEY)];
    // Agent runtimes (specs/009 research.md R4-R6), reached by Open WebUI
    // through the gateway's chat listener (specs/010 R2).
    for a in agents.agents.iter().filter(|a| a.runtime.is_some()) {
        let n = &a.id;
        services.push_str(&crate::runtime::compose_service(n));
        let [own, model] = crate::runtime::networks(n);
        for net in [&own, &model] {
            networks.push_str(&internal_network(net));
        }
        gateway_nets.push(format!(
            "      {own}:\n        aliases: [{}]\n",
            crate::runtime::gateway_alias(n)
        ));
        litellm_nets.push(model);
        urls.push(crate::runtime::chat_url(n));
        keys.push(format!(
            "${{{}:-pending}}",
            secrets::agent_key(n, secrets::API_KEY)
        ));
    }
    if !litellm_nets.is_empty() {
        gateway_nets.push(format!(
            "      chat:\n        aliases: [{}]\n",
            crate::runtime::CHAT_ALIAS
        ));
        services.push_str(&format!(
            "  litellm:\n    networks: [{}]\n",
            litellm_nets.join(", ")
        ));
        services.push_str(&format!(
            "  open-webui:\n    environment:\n      OPENAI_API_BASE_URLS: \"{}\"\n      OPENAI_API_KEYS: \"{}\"\n      ENABLE_FORWARD_USER_INFO_HEADERS: \"true\"\n      FORWARD_USER_INFO_HEADER_JWT_SECRET: ${{{}:?run sesh up}}\n",
            urls.join(";"),
            keys.join(";"),
            secrets::WEBUI_JWT_SECRET
        ));
    }
    // Agent browsers (specs/010 research.md R3, R4): one network, shared
    // only with the gateway, whose alias there is the egress proxy.
    for a in agents
        .agents
        .iter()
        .filter(|a| a.features.iter().any(|c| c == "browser"))
    {
        let n = &a.id;
        services.push_str(&browser_compose_service(n));
        networks.push_str(&internal_network(&format!("browser-{n}")));
        gateway_nets.push(format!(
            "      browser-{n}:\n        aliases: [gateway-browser-{n}]\n"
        ));
        volumes.push_str(&format!("  browser-{n}-profile: {{}}\n"));
    }
    // An executor only for an agent granted scripts (ADR 0044 d4).
    for a in agents.agents.iter().filter(|a| a.scripts) {
        let n = &a.id;
        services.push_str(&format!(
            "  executor-{n}:\n    image: ${{SESH_EXECUTOR_IMAGE:-sesh-executor:dev}}\n    environment:\n      SESH_GATEWAY_ADDRESS: gateway-exec-{n}:7001\n    networks: [exec-{n}]\n    read_only: true\n    tmpfs: [/var/lib/sesh-executor]\n    cap_drop: [ALL]\n    security_opt: [\"no-new-privileges:true\"]\n    mem_limit: 512m\n    pids_limit: 256\n    healthcheck:\n      test: [\"CMD\", \"/usr/local/bin/sesh-executor-supervisor\", \"health\"]\n      interval: 5s\n      timeout: 5s\n      retries: 30\n      start_period: 60s\n      start_interval: 1s\n    restart: unless-stopped\n"
        ));
        networks.push_str(&internal_network(&format!("exec-{n}")));
        // The gateway's executor listener binds only here (#25).
        gateway_nets.push(format!(
            "      exec-{n}:\n        aliases: [gateway-exec-{n}]\n"
        ));
    }
    if kiwix {
        services.push_str(&format!(
            "  kiwix:\n    image: {KIWIX_IMAGE}\n    command: [\"*.zim\"]\n    volumes:\n      - ${{SESH_DATA_DIR:?}}/kiwix:/data:ro\n    networks: [search]\n    read_only: true\n    tmpfs: [/tmp]\n    cap_drop: [ALL]\n    security_opt: [\"no-new-privileges:true\"]\n    mem_limit: 512m\n    pids_limit: 256\n    healthcheck:\n      test: [\"CMD-SHELL\", \"wget -q -O /dev/null http://127.0.0.1:8080/\"]\n      interval: 10s\n      timeout: 5s\n      retries: 30\n    restart: unless-stopped\n"
        ));
    }
    let mut out = String::from(
        "# Generated by `sesh up` from gateway/agents.toml. Do not edit.\nservices:\n",
    );
    // specs/022 (ADR 0029): the gateway starts scheduled runs with each
    // runtime's API key, and posts results with each owner's Open WebUI
    // chat key. Both come from secrets.env by name; a chat key is empty
    // until `sesh up` has had Open WebUI issue it.
    let mut gateway_env = String::new();
    let mut owners = std::collections::BTreeSet::new();
    for a in agents.agents.iter().filter(|a| a.runtime.is_some()) {
        gateway_env.push_str(&format!(
            "      {}: ${{{}:-}}\n",
            sesh_core::util::runtime_key_env(&a.id),
            secrets::agent_key(&a.id, secrets::API_KEY)
        ));
        owners.insert(a.owner.as_str());
    }
    for o in owners {
        gateway_env.push_str(&format!(
            "      {}: ${{{}:-}}\n",
            sesh_core::util::chat_key_env(o),
            secrets::chat_key(o)
        ));
    }
    if !gateway_nets.is_empty() || !gateway_env.is_empty() {
        out.push_str("  gateway:\n");
        if !gateway_env.is_empty() {
            out.push_str(&format!("    environment:\n{gateway_env}"));
        }
        if !gateway_nets.is_empty() {
            // Compose merges a service's `networks` across files, so this
            // adds the executor networks to the gateway's own (specs/008).
            out.push_str(&format!("    networks:\n{}", gateway_nets.concat()));
        }
    }
    out.push_str(&services);
    if services.is_empty() && gateway_nets.is_empty() {
        out = String::from("# Generated by `sesh up`: no agents yet.\nservices: {}\n");
    }
    if !networks.is_empty() {
        out.push_str("networks:\n");
        out.push_str(&networks);
    }
    if !volumes.is_empty() {
        out.push_str("volumes:\n");
        out.push_str(&volumes);
    }
    out
}

/// An agent's browser container (specs/010 research.md R3): Chromium,
/// hardened, its profile in a volume, its proxy the gateway: its Compose
/// service block, for the generated overlay.
pub fn browser_compose_service(agent: &str) -> String {
    format!(
        "  browser-{agent}:\n    image: ${{SESH_BROWSER_IMAGE:-sesh-browser:dev}}\n    environment:\n      SESH_PROXY: http://gateway-browser-{agent}:7004\n    volumes:\n      - browser-{agent}-profile:/profile\n    networks: [browser-{agent}]\n    read_only: true\n    tmpfs: [/tmp, \"/home/browser:uid=10001,gid=10001\"]\n    shm_size: 512m\n    cap_drop: [ALL]\n    security_opt: [\"no-new-privileges:true\", \"seccomp=${{SESH_DATA_DIR:?}}/compose/browser-seccomp.json\"]\n    mem_limit: 1536m\n    pids_limit: 512\n    healthcheck:\n      test: [\"CMD-SHELL\", \"bash -c 'exec 3<>/dev/tcp/127.0.0.1/9223'\"]\n      interval: 5s\n      timeout: 5s\n      retries: 30\n      start_period: 60s\n      start_interval: 1s\n    depends_on:\n      gateway:\n        condition: service_healthy\n    restart: unless-stopped\n"
    )
}

/// The gateway's alias on each executor's network (one for each agent
/// granted scripts), for `gateway.toml`: its executor listener binds only
/// there (#25), and nowhere when there is none (ADR 0044 d4).
pub fn executor_listen(agents: &AgentsFile) -> Vec<String> {
    agents
        .agents
        .iter()
        .filter(|a| a.scripts)
        .map(|a| format!("gateway-exec-{}", a.id))
        .collect()
}

/// The gateway's alias on each agent runtime's network, for `gateway.toml`.
pub fn agent_listen(agents: &AgentsFile) -> Vec<String> {
    agents
        .agents
        .iter()
        .filter(|a| a.runtime.is_some())
        .map(|a| crate::runtime::gateway_alias(&a.id))
        .collect()
}

/// The model behind `sesh-embed`, as the router serves it: the test-only
/// inference stack's when it serves the alias, else `sesh.toml`'s.
pub fn embed_model(config: &Config) -> Option<String> {
    let stack = crate::inference_stack::selected(config).unwrap_or_default();
    stack
        .iter()
        .find(|m| m.alias == "sesh-embed")
        .map(|m| m.name.to_string())
        .or_else(|| config.channel_aliases().get("sesh-embed").cloned())
}

/// The gateway's model channel's aliases as the router serves them
/// (specs/026): `sesh.toml`'s, `sesh-vision`, and in a test stack those the
/// inference stack serves (specs/025).
pub fn channel_aliases(config: &Config) -> Result<Vec<String>> {
    let mut out: Vec<String> = config.channel_aliases().into_keys().collect();
    for m in crate::inference_stack::selected(config)? {
        if sesh_core::is_channel_alias(m.alias) && !out.iter().any(|a| a == m.alias) {
            out.push(m.alias.to_string());
        }
    }
    out.sort();
    Ok(out)
}

/// The gateway's settings as it should run them: in stub mode every
/// upstream is the stub's fakes, so nothing reaches the internet.
pub fn effective_gateway(config: &Config) -> GatewaySettings {
    let mut g = config.gateway.clone();
    // Who may frame the gateway's cards (specs/031).
    g.webui_origins = config.webui_origins();
    // Which channel aliases the router serves (specs/026).
    g.channel.aliases = channel_aliases(config).unwrap_or_default();
    // Each model's context limit, for the gateway's own calls (specs/029).
    g.channel.context = config.context_limits();
    // The embedding model's name marks each passage's vector (specs/027).
    g.search.embed_model = embed_model(config).unwrap_or_default();
    if is_stub(config) {
        for c in FAKED_SERVICES {
            g.outside.insert(c.to_string(), STUB_UPSTREAM.into());
        }
        if !strict() {
            relax(&mut g);
        }
        // Search's models are the stub's stand-ins, or the test-only
        // inference stack's tiny ones: either way their numbers aren't a
        // household model's, so the thresholds are theirs (specs/027).
        let tiny = g.search.embed_model == crate::inference_stack::EMBED_MODEL;
        g.search.dimensions.get_or_insert(if tiny {
            crate::inference_stack::EMBED_DIMENSIONS
        } else {
            crate::config::STUB_DIMENSIONS
        });
        if tiny {
            let (query, passage) = crate::inference_stack::EMBED_PREFIXES;
            g.search.query_prefix = query.into();
            g.search.passage_prefix = passage.into();
        } else {
            // The stub's hashed words score unrelated text near 0, not 0.7:
            // the core's search, and the memory feature's own setting.
            g.search.min_similarity = 0.2;
            let memory = g
                .features
                .entry("memory".into())
                .or_insert_with(|| serde_json::json!({}));
            if memory.get("min_similarity").is_none() {
                memory["min_similarity"] = serde_json::json!(0.2);
            }
        }
    }
    g
}

/// Writes `text` to `path` through a temporary file in the same directory,
/// readable by the container that mounts it (Postgres runs as its own user).
pub(super) fn write_readable(path: &Path, text: &str) -> Result<()> {
    sesh_core::util::write_atomic(path, text, 0o644)?;
    #[cfg(unix)]
    if let Some(d) = path.parent() {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(d, std::fs::Permissions::from_mode(0o755))?;
    }
    Ok(())
}

/// The file of the people's folders (specs/108, ADR 0104).
pub const FOLDERS_FILE: &str = "folders.yaml";

/// A volume for each person, mounted into the gateway alone at
/// `/folders/<digest>` (never their name). Pure.
pub fn folders_overlay(people: &[String]) -> String {
    let mut out = String::from(
        "# Generated by `sesh up` from gateway/users.toml: each person's folder (specs/108). Do not edit.
",
    );
    if people.is_empty() {
        out.push_str(
            "services: {}
",
        );
        return out;
    }
    let mut digests: Vec<String> = people.iter().map(|p| sesh_core::owner_folder(p)).collect();
    digests.sort();
    digests.dedup();
    out.push_str(
        "services:
  gateway:
    volumes:
",
    );
    for d in &digests {
        out.push_str(&format!(
            "      - folder-{d}:/folders/{d}
"
        ));
    }
    out.push_str(
        "volumes:
",
    );
    for d in &digests {
        out.push_str(&format!(
            "  folder-{d}: {{}}
"
        ));
    }
    out
}

/// Writes the Compose files and the gateway's config into the data dir and
/// returns the files to pass to `docker compose`.
pub fn write_compose_files(dir: &Path, config: &Config) -> Result<Vec<PathBuf>> {
    let cdir = dir.join("compose");
    std::fs::create_dir_all(&cdir)?;
    std::fs::write(cdir.join("compose.yaml"), COMPOSE_YAML)?;
    std::fs::write(
        cdir.join("searxng-settings.yml"),
        searxng_settings(&config.searxng.engines),
    )?;
    std::fs::write(cdir.join("browser-seccomp.json"), BROWSER_SECCOMP)?;
    // Postgres's login rules (specs/008 R10): local administration only,
    // until `sesh up` has read the networks' ranges.
    let hba_dir = dir.join(crate::pg_hba::DIR);
    std::fs::create_dir_all(&hba_dir)?;
    let hba = hba_dir.join(crate::pg_hba::FILE);
    if !hba.exists() {
        write_readable(&hba, &crate::pg_hba::initial())?;
    }
    // The operator's stylesheet (specs/035): the default if there is
    // none, so Compose mounts a file; never overwritten.
    crate::init::ensure_theme(dir)?;
    // The list of bad sites (specs/090), the same way.
    crate::init::ensure_bad_sites(dir)?;
    let gdir = agent::gateway_dir(dir);
    std::fs::create_dir_all(&gdir)?;
    let agents = agent::load(dir)?;
    if !gdir.join(sesh_core::AGENTS_FILE).exists() {
        agents.save(&gdir)?;
    }
    write_runtime_files(dir, &agents)?;
    let mut gw = effective_gateway(config);
    gw.agent_listen = agent_listen(&agents);
    gw.executor_listen = Some(executor_listen(&agents));
    gw.browser.agents = agents
        .agents
        .iter()
        .filter(|a| a.features.iter().any(|c| c == "browser"))
        .map(|a| a.id.clone())
        .collect();
    if agents.agents.iter().any(|a| a.runtime.is_some()) {
        gw.browser.chat_alias = crate::runtime::CHAT_ALIAS.into();
    }
    std::fs::write(gdir.join("gateway.toml"), toml::to_string_pretty(&gw)?)?;
    let mut files = vec![cdir.join("compose.yaml")];
    if is_stub(config) {
        std::fs::write(cdir.join("compose.stub.yaml"), COMPOSE_STUB_YAML)?;
        files.push(cdir.join("compose.stub.yaml"));
        let relax_file = cdir.join("compose.relax.yaml");
        if strict() {
            let _ = std::fs::remove_file(&relax_file);
        } else {
            std::fs::write(&relax_file, COMPOSE_RELAX_YAML)?;
            files.push(relax_file);
        }
    }
    // The test-only inference stack (specs/025): written only when
    // asked for, and removed otherwise.
    let overlay = cdir.join(crate::inference_stack::COMPOSE_FILE);
    if crate::inference_stack::selected(config)?.is_empty() {
        let _ = std::fs::remove_file(&overlay);
    } else {
        std::fs::write(&overlay, crate::inference_stack::COMPOSE_INFERENCE_YAML)?;
        files.push(overlay);
    }
    std::fs::write(
        cdir.join("generated.yaml"),
        generated_overlay(&agents, has_zim_files(dir)),
    )?;
    files.push(cdir.join("generated.yaml"));
    let people: Vec<String> = crate::user::load(dir)?
        .users
        .iter()
        .map(|u| u.name.clone())
        .collect();
    std::fs::write(cdir.join(FOLDERS_FILE), folders_overlay(&people))?;
    files.push(cdir.join(FOLDERS_FILE));
    // What ntfy's proxy opens, and the router's way to the household's
    // inference server (specs/073).
    std::fs::write(
        cdir.join(crate::ways_out::FILE),
        crate::ways_out::overlay(config)?,
    )?;
    files.push(cdir.join(crate::ways_out::FILE));
    Ok(files)
}

/// Each agent runtime's credentials file (specs/019 data-model.md),
/// written only when it changes. The router key is `pending` until `sesh
/// up` has created it; the runtime is recreated when its file changes.
/// Returns the runtimes whose files changed.
pub fn write_runtime_files(dir: &Path, agents: &AgentsFile) -> Result<Vec<String>> {
    let secrets = Secrets::load(dir)?;
    // Every turn runs on `agent-main`: its limit is the runtime's (specs/030).
    let context = Config::load(dir)?
        .context_limits()
        .get(crate::config::REQUIRED_ALIAS)
        .copied();
    let mut changed = vec![];
    for a in agents.agents.iter().filter(|a| a.runtime.is_some()) {
        let n = &a.id;
        let token = std::fs::read_to_string(agent::token_path(dir, n))
            .with_context(|| format!("agent {n} has no token; remove and add it again"))?;
        let get = |what: &str| {
            secrets
                .get(&secrets::agent_key(n, what))
                .unwrap_or("pending")
                .to_string()
        };
        let env = crate::runtime::write_if_changed(
            &crate::runtime::env_path(dir, n),
            &crate::runtime::env_text(
                n,
                token.trim(),
                &get(secrets::ROUTER_KEY),
                &get(secrets::API_KEY),
                context,
            ),
            true,
        )?;
        if env {
            changed.push(crate::runtime::service(n));
        }
    }
    Ok(changed)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// specs/065: the operator's shell doesn't reach the stack's test
    /// switch or the browser's command line.
    #[test]
    fn the_operators_shell_sets_no_test_switch_or_browser_flag() {
        assert!(
            COMPOSE_YAML.contains("\n      SESH_GATEWAY_TEST_FEATURES: \"0\"\n"),
            "the gateway's test features are off in compose.yaml"
        );
        assert!(!COMPOSE_YAML.contains("${SESH_GATEWAY_TEST_FEATURES"));
        assert!(COMPOSE_RELAX_YAML.contains("SESH_GATEWAY_TEST_FEATURES: \"1\""));
        assert!(!browser_compose_service("sam").contains("SESH_BROWSER_FLAGS"));
        assert!(
            !include_str!("../../../../deploy/browser/start.sh").contains("SESH_BROWSER_FLAGS")
        );
    }

    /// Threat model F32: SearXNG keeps only the configured engines and
    /// turns each on; the shipped file is what the default writes.
    #[test]
    fn searxng_asks_only_the_configured_engines_each_turned_on() {
        let default = crate::config::Searxng::default().engines;
        assert_eq!(searxng_settings(&default), SEARXNG_SETTINGS);
        let some = vec!["mojeek".to_string(), "Torznab EZTV".to_string()];
        let s = searxng_settings(&some);
        assert!(
            s.contains("    keep_only:\n      - \"mojeek\"\n      - \"Torznab EZTV\"\nengines:\n"),
            "{s}"
        );
        assert!(
            s.contains("  - name: \"mojeek\"\n    disabled: false\n    inactive: false\n"),
            "{s}"
        );
        assert!(!s.contains("duckduckgo") && !s.contains("wikipedia"), "{s}");
        assert!(
            s.contains("    - json\n")
                && s.contains("  limiter: false\n")
                && s.ends_with("      - http://searxng-out:3128\n"),
            "{s}"
        );
    }

    /// The engine list is the pinned image's: written from the image
    /// compose.yaml runs (`scripts/searxng-engines.sh`).
    #[test]
    fn the_engine_list_is_the_pinned_images() {
        let image = COMPOSE_YAML
            .lines()
            .find_map(|l| l.trim().strip_prefix("image: searxng/searxng:"))
            .expect("compose.yaml's searxng image");
        let list = include_str!("../../../../deploy/searxng/engines.txt");
        assert!(
            list.contains(&format!("\n# image: searxng/searxng:{image}\n")),
            "deploy/searxng/engines.txt is from another image: run scripts/searxng-engines.sh"
        );
        let known: Vec<_> = crate::config::known_engines().collect();
        assert!(known.len() > 100, "{}", known.len());
        for (name, state) in &known {
            assert!(["on", "disabled", "inactive"].contains(state), "{name}");
        }
        for name in crate::config::DEFAULT_ENGINES {
            assert!(known.iter().any(|(n, _)| *n == name), "{name}");
        }
    }
}
