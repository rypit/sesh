//! `sesh.toml`: the operator's inference setting, model aliases and ports
//! (data-model.md, Config). Unknown keys are an error.

use anyhow::{Context, Result, bail};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::Path;

pub const FILE_NAME: &str = "sesh.toml";
pub const REQUIRED_ALIAS: &str = "agent-main";

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Config {
    pub inference: Inference,
    pub aliases: BTreeMap<String, String>,
    #[serde(default)]
    pub ports: Ports,
    /// The gateway's limits, home location and upstreams (feature 002).
    #[serde(default)]
    pub gateway: sesh_core::GatewaySettings,
    /// How phones reach the approval channel (specs/017 research.md R9).
    #[serde(default)]
    pub ntfy: Ntfy,
    /// How many tokens the model behind each alias takes in one call
    /// (specs/029): a fact about the model, said by the operator.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub context: BTreeMap<String, u32>,
    /// Which search engines SearXNG asks (threat model F32): each one
    /// sees every query.
    #[serde(default)]
    pub searxng: Searxng,
    /// The voice replies are read in (specs/095 FR-003): needed with the
    /// `voice-out` alias, and only with it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub voice: Option<Voice>,
}

/// `[voice]`: how the text-to-speech model behind `voice-out` is asked.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Voice {
    /// A voice the model has, by the name the inference server knows it.
    /// sesh names none of its own (principle IX).
    pub name: String,
}

/// The most characters of `[voice] name`.
pub const VOICE_NAME_MAX: usize = 60;

/// `[searxng]`: the engines the web feature's searches go to.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Searxng {
    /// Engine names as SearXNG ships them (`deploy/searxng/engines.txt`).
    #[serde(default = "default_engines")]
    pub engines: Vec<String>,
}

impl Default for Searxng {
    fn default() -> Self {
        Searxng {
            engines: default_engines(),
        }
    }
}

/// The engines sesh asks unless `sesh.toml` says otherwise: two general
/// web engines and Wikipedia.
pub const DEFAULT_ENGINES: [&str; 3] = ["duckduckgo", "brave", "wikipedia"];

/// The most engines `[searxng] engines` may name.
pub const MAX_ENGINES: usize = 20;

/// Where the engine names are listed, for the operator.
pub const ENGINES_DOC: &str = "https://docs.searxng.org/user/configured_engines.html";

fn default_engines() -> Vec<String> {
    DEFAULT_ENGINES.map(String::from).to_vec()
}

/// Every engine the pinned SearXNG image ships, as `scripts/searxng-engines.sh`
/// wrote them from it.
const ENGINES_TXT: &str = include_str!("../../../deploy/searxng/engines.txt");

/// Each engine's line: its name, how it ships and its hosts.
fn engine_lines() -> impl Iterator<Item = (&'static str, &'static str, &'static str)> {
    ENGINES_TXT
        .lines()
        .filter(|l| !l.starts_with('#') && !l.trim().is_empty())
        .filter_map(|l| {
            let mut f = l.splitn(3, '\t');
            Some((f.next()?, f.next()?, f.next().unwrap_or("")))
        })
}

/// The engine names the pinned SearXNG knows, with how it ships each
/// (`on`, `disabled` or `inactive`).
pub fn known_engines() -> impl Iterator<Item = (&'static str, &'static str)> {
    engine_lines().map(|(name, state, _)| (name, state))
}

/// The hosts engine `name`'s code and settings name (specs/083).
pub fn engine_hosts(name: &str) -> impl Iterator<Item = &'static str> {
    engine_lines()
        .find(|(n, _, _)| *n == name)
        .map(|(_, _, hosts)| hosts)
        .unwrap_or("")
        .split_whitespace()
}

/// The domain a person registers for `host` (`html.duckduckgo.com` is
/// `duckduckgo.com`), or the host itself when the suffix list knows none.
fn registered_domain(host: &str) -> String {
    psl::domain_str(host).unwrap_or(host).to_string()
}

/// The comment written above `[searxng]` in `sesh.toml`.
const SEARXNG_NOTE: &str = "\
# Search engines SearXNG asks; each one sees every query. Names as
# SearXNG ships them: the Name column of
# https://docs.searxng.org/user/configured_engines.html, and every name
# this install's SearXNG knows is in deploy/searxng/engines.txt in the
# sesh repository. An engine SearXNG ships disabled or inactive is turned
# on when named here; inactive ones often need an API key or meet a
# CAPTCHA, so they may return nothing. SearXNG reaches only those engines'
# domains, as that file lists their hosts.
";

/// One setting a real install still lacks (specs/029 FR-002).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Missing {
    /// What it is, in the operator's words.
    pub what: &'static str,
    /// The `sesh.toml` table and line that set it.
    pub table: &'static str,
    pub line: String,
    /// The `sesh init` flag that sets it.
    pub flag: &'static str,
}

/// The lines to add to `sesh.toml` for `missing`, grouped by table.
pub fn missing_toml(missing: &[Missing]) -> String {
    let mut out = String::new();
    let mut table = "";
    for m in missing {
        if m.table != table {
            if !out.is_empty() {
                out.push('\n');
            }
            out.push_str(&format!("[{}]\n", m.table));
            table = m.table;
        }
        out.push_str(&m.line);
        out.push('\n');
    }
    out
}

/// The stub's stand-ins' context limits, and what any alias gets in stub
/// mode when sesh knows no better. The chat model's is a common real
/// one: every feature's tools (about 7,000 tokens as the runtime counts
/// them, specs/038) must fit a turn with room to spare. The vision
/// model's stays what the test-only inference stack serves.
const STUB_CONTEXT: [(&str, u32); 4] = [
    ("agent-main", 32768),
    ("sesh-vision", 8192),
    ("sesh-embed", 512),
    ("sesh-rerank", 512),
];

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Ntfy {
    /// The address phones open ntfy at: the server's tailnet name.
    #[serde(default = "default_ntfy_base")]
    pub base_url: String,
    /// Where ntfy asks Apple to wake iOS phones (only a message id and a
    /// hashed topic go there); empty for none. Stub stacks never use it.
    #[serde(default = "default_ntfy_upstream")]
    pub upstream_base_url: String,
}

impl Default for Ntfy {
    fn default() -> Self {
        Ntfy {
            base_url: default_ntfy_base(),
            upstream_base_url: default_ntfy_upstream(),
        }
    }
}

fn default_ntfy_base() -> String {
    "http://127.0.0.1:8090".into()
}

fn default_ntfy_upstream() -> String {
    "https://ntfy.sh".into()
}

impl Searxng {
    /// One to [`MAX_ENGINES`] engines, each once, each one the pinned
    /// SearXNG ships.
    pub fn validate(&self) -> Result<()> {
        if self.engines.is_empty() || self.engines.len() > MAX_ENGINES {
            bail!("searxng.engines must name 1 to {MAX_ENGINES} engines");
        }
        for (i, name) in self.engines.iter().enumerate() {
            if self.engines[..i].contains(name) {
                bail!("searxng.engines names {name:?} twice");
            }
            if !known_engines().any(|(n, _)| n == name) {
                bail!(
                    "searxng.engines: SearXNG has no engine named {name:?}. Names are case-sensitive; they are the Name column of {ENGINES_DOC}, and every one this install knows is in deploy/searxng/engines.txt"
                );
            }
            if engine_hosts(name).next().is_none() {
                bail!(
                    "searxng.engines: the engine {name:?} names no host (it needs one set up for it), so SearXNG's way out can't open it (specs/083); pick another engine"
                );
            }
        }
        Ok(())
    }

    /// The domains SearXNG's way out opens: each engine's hosts' domains,
    /// sorted and each once (specs/083, #198).
    pub fn domains(&self) -> Vec<String> {
        let mut d: Vec<String> = self
            .engines
            .iter()
            .flat_map(|e| engine_hosts(e).map(registered_domain))
            .collect();
        d.sort();
        d.dedup();
        d
    }
}

/// Whether a URL's host is this machine (a phone can't open it).
impl Config {
    /// The addresses people open Open WebUI at: what `sesh.toml` says,
    /// or else the host the approval links use, on Open WebUI's port or
    /// with none (on this machine alone, both of its loopback names).
    pub fn webui_origins(&self) -> Vec<String> {
        if !self.gateway.webui_origins.is_empty() {
            return self.gateway.webui_origins.clone();
        }
        let url = self.gateway.approvals_base_url.trim();
        let (scheme, rest) = url.split_once("://").unwrap_or(("http", url));
        let authority = rest.split(['/', '?', '#']).next().unwrap_or_default();
        let host = match authority.strip_prefix('[') {
            Some(v6) => format!("[{}]", v6.split(']').next().unwrap_or_default()),
            None => authority.split(':').next().unwrap_or_default().to_string(),
        };
        let port = self.ports.webui;
        if is_loopback_url(url) {
            vec![
                format!("http://127.0.0.1:{port}"),
                format!("http://localhost:{port}"),
            ]
        } else {
            // Served on its own port, or as the host's default site.
            vec![
                format!("{scheme}://{host}:{port}"),
                format!("{scheme}://{host}"),
            ]
        }
    }
}

pub fn is_loopback_url(url: &str) -> bool {
    let rest = url.split_once("://").map(|(_, r)| r).unwrap_or(url);
    let host = rest.split(['/', '?', '#']).next().unwrap_or("");
    let host = if let Some(h) = host.strip_prefix('[') {
        h.split(']').next().unwrap_or("")
    } else {
        host.rsplit_once(':').map(|(h, _)| h).unwrap_or(host)
    };
    host == "localhost" || host == "::1" || host.starts_with("127.")
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Inference {
    pub base_url: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub api_key_env: Option<String>,
    #[serde(default = "default_timeout")]
    pub timeout_secs: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Ports {
    #[serde(default = "default_webui_port")]
    pub webui: u16,
    #[serde(default = "default_router_port")]
    pub router: u16,
    /// The gateway's admin API, on this host's loopback only (specs/017).
    #[serde(default = "default_admin_port")]
    pub admin: u16,
}

impl Default for Ports {
    fn default() -> Self {
        Ports {
            webui: default_webui_port(),
            router: default_router_port(),
            admin: default_admin_port(),
        }
    }
}

fn default_timeout() -> u64 {
    120
}
fn default_webui_port() -> u16 {
    3000
}
fn default_router_port() -> u16 {
    4000
}

fn default_admin_port() -> u16 {
    7005
}

/// The stub's stand-ins for search's models, and their vector size.
pub const STUB_SEARCH_MODELS: [(&str, &str); 2] =
    [("sesh-embed", "stub-embed"), ("sesh-rerank", "stub-rerank")];
pub const STUB_DIMENSIONS: u32 = 384;

impl Config {
    /// A config with one inference server and `agent-main` mapped to `model`.
    pub fn new(base_url: &str, model: &str) -> Self {
        let mut aliases = BTreeMap::new();
        aliases.insert(REQUIRED_ALIAS.to_string(), model.to_string());
        Config {
            inference: Inference {
                base_url: base_url.to_string(),
                api_key_env: None,
                timeout_secs: default_timeout(),
            },
            aliases,
            ports: Ports::default(),
            gateway: sesh_core::GatewaySettings::default(),
            ntfy: Ntfy::default(),
            context: BTreeMap::new(),
            searxng: Searxng::default(),
            voice: None,
        }
    }

    /// A real install's whole inference configuration, for tests.
    #[cfg(test)]
    pub fn complete(mut self) -> Self {
        self.aliases.insert("sesh-embed".into(), "embedder".into());
        self.aliases.insert("sesh-rerank".into(), "reranker".into());
        for (alias, tokens) in [
            ("agent-main", 32768),
            ("sesh-embed", 512),
            ("sesh-rerank", 512),
        ] {
            self.context.insert(alias.into(), tokens);
        }
        self.gateway.search.dimensions = Some(1024);
        self
    }

    pub fn parse(text: &str) -> Result<Self> {
        let config: Config = toml::from_str(text).map_err(|e| {
            // specs/016: the Household's approval topic is gone.
            if e.to_string().contains("ntfy_topic") {
                anyhow::anyhow!(
                    "sesh.toml has gateway.ntfy_topic, the Household's approval topic, which sesh no longer has: delete that line"
                )
            } else {
                anyhow::Error::new(e).context("sesh.toml is not valid")
            }
        })?;
        config.validate()?;
        Ok(config)
    }

    pub fn to_toml(&self) -> Result<String> {
        let text = toml::to_string_pretty(self)?;
        Ok(match text.find("[searxng]\n") {
            Some(at) => format!("{}{SEARXNG_NOTE}{}", &text[..at], &text[at..]),
            None => text,
        })
    }

    pub fn load(dir: &Path) -> Result<Self> {
        let path = dir.join(FILE_NAME);
        let text = std::fs::read_to_string(&path)
            .with_context(|| format!("can't read {}; run `sesh init` first", path.display()))?;
        Self::parse(&text)
    }

    pub fn save(&self, dir: &Path) -> Result<()> {
        self.validate()?;
        std::fs::write(dir.join(FILE_NAME), self.to_toml()?)?;
        Ok(())
    }

    /// The aliases chats use: every one that isn't the gateway's own
    /// (specs/026 research R2) or a speech model's (specs/095 FR-002).
    /// Client keys are limited to these.
    pub fn chat_aliases(&self) -> Vec<String> {
        self.aliases
            .keys()
            .filter(|a| !sesh_core::is_channel_alias(a) && !sesh_core::is_voice_alias(a))
            .cloned()
            .collect()
    }

    /// The voice aliases that are set, `voice-in` first (specs/095
    /// FR-001): empty means voice is off.
    pub fn voice_aliases(&self) -> Vec<&'static str> {
        [sesh_core::VOICE_IN, sesh_core::VOICE_OUT]
            .into_iter()
            .filter(|a| self.aliases.contains_key(*a))
            .collect()
    }

    /// The voice replies are read in, when `voice-out` is set.
    pub fn voice_name(&self) -> Option<&str> {
        self.aliases
            .contains_key(sesh_core::VOICE_OUT)
            .then(|| self.voice.as_ref().map(|v| v.name.as_str()))
            .flatten()
    }

    /// The gateway's model channel's aliases and their models: those
    /// `sesh.toml` names, and `sesh-vision`, which follows `agent-main`'s
    /// model unless named.
    pub fn channel_aliases(&self) -> BTreeMap<String, String> {
        let mut out: BTreeMap<String, String> = self
            .aliases
            .iter()
            .filter(|(a, _)| sesh_core::is_channel_alias(a))
            .map(|(a, m)| (a.clone(), m.clone()))
            .collect();
        if let Some(main) = self.aliases.get(REQUIRED_ALIAS) {
            out.entry(sesh_core::CHANNEL_TEXT_ALIAS.to_string())
                .or_insert_with(|| main.clone());
        }
        // In stub mode the stub answers search's two models too, with
        // made-up but repeatable numbers (specs/027 quickstart.md).
        if self.inference.base_url == crate::init::STUB_URL {
            for (alias, model) in STUB_SEARCH_MODELS {
                out.entry(alias.to_string())
                    .or_insert_with(|| model.to_string());
            }
        }
        out
    }

    /// What a real install still lacks of its inference configuration
    /// (specs/029 FR-002): three models, the embedding model's vector
    /// size, and a context limit for each model. Nothing in stub mode,
    /// where the stub stands in for all of it.
    pub fn missing_inference(&self) -> Vec<Missing> {
        if self.inference.base_url == crate::init::STUB_URL {
            return vec![];
        }
        let mut out = vec![];
        let models = [
            ("sesh-embed", "the embedding model", "--embed-model"),
            ("sesh-rerank", "the reranking model", "--rerank-model"),
        ];
        for (alias, what, flag) in models {
            if !self.aliases.contains_key(alias) {
                out.push(Missing {
                    what,
                    table: "aliases",
                    line: format!("{alias} = \"<{what} on your inference server>\""),
                    flag,
                });
            }
        }
        let limits = [
            (
                REQUIRED_ALIAS,
                "the chat model's context limit",
                "--context",
            ),
            (
                "sesh-embed",
                "the embedding model's context limit",
                "--embed-context",
            ),
            (
                "sesh-rerank",
                "the reranking model's context limit",
                "--rerank-context",
            ),
        ];
        for (alias, what, flag) in limits {
            if !self.context.contains_key(alias) {
                out.push(Missing {
                    what,
                    table: "context",
                    line: format!("{alias} = <tokens the model takes in one call>"),
                    flag,
                });
            }
        }
        // Every other chat alias the operator added is a model agents may
        // run on: its limit is needed as much as `agent-main`'s.
        for alias in self.chat_aliases() {
            if alias != REQUIRED_ALIAS && !self.context.contains_key(&alias) {
                out.push(Missing {
                    what: "a chat model's context limit",
                    table: "context",
                    line: format!("{alias} = <tokens the model takes in one call>"),
                    flag: "(edit sesh.toml)",
                });
            }
        }
        // `sesh-vision` follows `agent-main` unless the operator named a
        // model of its own; then its limit is its own too.
        let vision = sesh_core::CHANNEL_TEXT_ALIAS;
        if self.aliases.contains_key(vision) && !self.context.contains_key(vision) {
            out.push(Missing {
                what: "the vision model's context limit",
                table: "context",
                line: format!("{vision} = <tokens the model takes in one call>"),
                flag: "(edit sesh.toml)",
            });
        }
        if self.gateway.search.dimensions.is_none() {
            out.push(Missing {
                what: "the embedding model's vector size",
                table: "gateway.search",
                line: "dimensions = <the embedding model's vector size>".into(),
                flag: "--embed-dimensions",
            });
        }
        out
    }

    /// The context limit of every alias the router serves, as the gateway
    /// should have it: `sesh.toml`'s, `sesh-vision` following `agent-main`
    /// unless it has its own, and in stub mode the stand-ins' own.
    pub fn context_limits(&self) -> BTreeMap<String, u32> {
        let mut out = self.context.clone();
        if self.inference.base_url == crate::init::STUB_URL {
            for (alias, tokens) in STUB_CONTEXT {
                out.entry(alias.to_string()).or_insert(tokens);
            }
        }
        if let Some(main) = out.get(REQUIRED_ALIAS).copied() {
            out.entry(sesh_core::CHANNEL_TEXT_ALIAS.to_string())
                .or_insert(main);
        }
        out
    }

    pub fn validate(&self) -> Result<()> {
        // specs/029 FR-001: a limit is for an alias there is, and sane.
        for (alias, tokens) in &self.context {
            let known = self.aliases.contains_key(alias) || alias == sesh_core::CHANNEL_TEXT_ALIAS;
            if !known {
                bail!("context.{alias}: there is no alias {alias} under [aliases]");
            }
            if sesh_core::is_voice_alias(alias) {
                bail!("context.{alias}: a voice alias takes no context limit");
            }
            if !sesh_core::CONTEXT_TOKENS.contains(tokens) {
                bail!(
                    "context.{alias} must be {} to {} tokens",
                    sesh_core::CONTEXT_TOKENS.start(),
                    sesh_core::CONTEXT_TOKENS.end()
                );
            }
        }
        // Written into ntfy's config: a plain URL, nothing that could end a line or a quote.
        for (key, v, may_be_empty) in [
            ("ntfy.base_url", &self.ntfy.base_url, false),
            ("ntfy.upstream_base_url", &self.ntfy.upstream_base_url, true),
        ] {
            let ok = (v.is_empty() && may_be_empty)
                || ((v.starts_with("http://") || v.starts_with("https://"))
                    && !v
                        .chars()
                        .any(|c| c.is_whitespace() || c.is_control() || c == '"' || c == '\\'));
            if !ok {
                bail!("{key} must be an http:// or https:// address");
            }
        }
        let url = &self.inference.base_url;
        if !(url.starts_with("http://") || url.starts_with("https://")) {
            bail!("inference.base_url must start with http:// or https:// (got {url:?})");
        }
        if url.contains("litellm:") {
            bail!("inference.base_url must point at the inference server, not the alias router");
        }
        if let Some(name) = &self.inference.api_key_env
            && (name.is_empty() || !name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_'))
        {
            bail!("inference.api_key_env must be an environment variable name");
        }
        if !(1..=600).contains(&self.inference.timeout_secs) {
            bail!("inference.timeout_secs must be between 1 and 600");
        }
        if !self.aliases.contains_key(REQUIRED_ALIAS) {
            bail!("aliases must include {REQUIRED_ALIAS}");
        }
        for (alias, model) in &self.aliases {
            let ok = !alias.is_empty()
                && alias.len() <= 40
                && alias
                    .chars()
                    .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-');
            if !ok {
                bail!("alias {alias:?} must be 1-40 characters of a-z, 0-9 and -");
            }
            if model.trim().is_empty() {
                bail!("alias {alias} has no model name");
            }
            // specs/026 research R2: `sesh-` aliases are the gateway's own
            // model channel's, and there are only the ones it uses.
            if sesh_core::is_channel_alias(alias) && sesh_core::channel_kind(alias).is_none() {
                bail!(
                    "alias {alias}: names starting with sesh- are the gateway's own; it uses {}",
                    sesh_core::CHANNEL_ALIASES.map(|(a, _)| a).join(", ")
                );
            }
        }
        // specs/095 FR-003: one voice, named by the operator, with
        // `voice-out` and only with it. It is written into a Compose
        // file and a JSON value, so it is held to plain characters.
        let out = self.aliases.contains_key(sesh_core::VOICE_OUT);
        match (&self.voice, out) {
            (None, true) => bail!(
                "aliases.{} needs a voice: add [voice] with name = \"<a voice the model has>\"",
                sesh_core::VOICE_OUT
            ),
            (Some(_), false) => bail!(
                "[voice] is for the {} alias, which isn't set under [aliases]",
                sesh_core::VOICE_OUT
            ),
            (Some(v), true) => {
                let ok = !v.name.is_empty()
                    && v.name.len() <= VOICE_NAME_MAX
                    && v.name
                        .chars()
                        .all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | '.'));
                if !ok {
                    bail!(
                        "voice.name must be 1-{VOICE_NAME_MAX} characters of letters, digits, _, - and ."
                    );
                }
            }
            (None, false) => {}
        }
        self.gateway.validate()?;
        self.searxng.validate()?;
        if self.ports.webui == self.ports.router {
            bail!("ports.webui and ports.router must differ");
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const GOOD: &str = r#"
[inference]
base_url = "http://192.168.1.20:11434/v1"

[aliases]
agent-main = "qwen3"
"#;

    #[test]
    fn open_webuis_addresses_follow_the_approval_links_unless_said() {
        // specs/031 FR-003.
        let mut c = Config::parse(GOOD).unwrap();
        assert_eq!(
            c.webui_origins(),
            ["http://127.0.0.1:3000", "http://localhost:3000"]
        );
        c.ports.webui = 8080;
        c.gateway.approvals_base_url = "https://box.tail1.ts.net:7002/".into();
        assert_eq!(
            c.webui_origins(),
            ["https://box.tail1.ts.net:8080", "https://box.tail1.ts.net"]
        );
        c.gateway.approvals_base_url = "http://[fd7a::1]:7002".into();
        assert_eq!(
            c.webui_origins(),
            ["http://[fd7a::1]:8080", "http://[fd7a::1]"]
        );
        c.gateway.webui_origins = vec!["https://chat.example.net".into()];
        assert_eq!(c.webui_origins(), ["https://chat.example.net"]);
    }

    #[test]
    fn parses_with_defaults() {
        let c = Config::parse(GOOD).unwrap();
        assert_eq!(c.inference.timeout_secs, 120);
        assert_eq!(c.ports, Ports::default());
        assert_eq!(c.aliases["agent-main"], "qwen3");
    }

    #[test]
    fn a_real_install_is_complete_only_with_three_models_a_size_and_their_limits() {
        // specs/029 FR-002: a configuration naming only a chat model is incomplete.
        let c = Config::parse(GOOD).unwrap();
        let m = c.missing_inference();
        let what: Vec<&str> = m.iter().map(|x| x.what).collect();
        assert_eq!(
            what,
            [
                "the embedding model",
                "the reranking model",
                "the chat model's context limit",
                "the embedding model's context limit",
                "the reranking model's context limit",
                "the embedding model's vector size",
            ]
        );
        let toml = missing_toml(&m);
        assert!(
            toml.starts_with("[aliases]\nsesh-embed = \"<the embedding model"),
            "{toml}"
        );
        assert!(toml.contains("\n[context]\nagent-main = <tokens"), "{toml}");
        assert!(
            toml.contains("\n[gateway.search]\ndimensions = <"),
            "{toml}"
        );
        assert!(m.iter().any(|x| x.flag == "--embed-dimensions"));
        // Complete: nothing is missing, and it round-trips.
        let full = format!(
            "{GOOD}sesh-embed = \"bge-m3\"\nsesh-rerank = \"bge-reranker\"\n\n[context]\nagent-main = 32768\nsesh-embed = 8192\nsesh-rerank = 512\n\n[gateway.search]\ndimensions = 1024\n"
        );
        let c = Config::parse(&full).unwrap();
        assert!(c.missing_inference().is_empty());
        assert_eq!(Config::parse(&c.to_toml().unwrap()).unwrap(), c);
        // The gateway gets every alias's limit; sesh-vision follows agent-main.
        let limits = c.context_limits();
        assert_eq!(limits["sesh-vision"], 32768);
        assert_eq!((limits["sesh-embed"], limits["sesh-rerank"]), (8192, 512));
        // A vision model of its own needs a limit of its own.
        let mut v = c.clone();
        v.aliases.insert("sesh-vision".into(), "small-vlm".into());
        let m = v.missing_inference();
        assert_eq!(m.len(), 1);
        assert_eq!(m[0].what, "the vision model's context limit");
        v.context.insert("sesh-vision".into(), 4096);
        assert!(v.missing_inference().is_empty());
        assert_eq!(v.context_limits()["sesh-vision"], 4096);
        // So does every chat alias beside agent-main.
        v.aliases.insert("agent-fast".into(), "small-model".into());
        let m = v.missing_inference();
        assert_eq!(m.len(), 1);
        assert_eq!(
            m[0].line,
            "agent-fast = <tokens the model takes in one call>"
        );
        v.context.insert("agent-fast".into(), 8192);
        assert!(v.missing_inference().is_empty());
        assert_eq!(v.context_limits()["agent-fast"], 8192);
    }

    #[test]
    fn the_voice_aliases_are_optional_and_are_not_chat_aliases() {
        // specs/095 FR-001 to FR-003.
        let c = Config::parse(GOOD).unwrap();
        assert!(c.voice_aliases().is_empty() && c.voice_name().is_none());
        assert!(!c.to_toml().unwrap().contains("voice"));
        // Either alone, or both.
        let only_in = Config::parse(&format!("{GOOD}voice-in = \"whisper\"\n")).unwrap();
        assert_eq!(only_in.voice_aliases(), ["voice-in"]);
        assert!(only_in.voice_name().is_none());
        let both = format!(
            "{GOOD}voice-in = \"whisper\"\nvoice-out = \"kokoro\"\n\n[voice]\nname = \"af_heart\"\n"
        );
        let c = Config::parse(&both).unwrap();
        assert_eq!(c.voice_aliases(), ["voice-in", "voice-out"]);
        assert_eq!(c.voice_name(), Some("af_heart"));
        assert_eq!(Config::parse(&c.to_toml().unwrap()).unwrap(), c);
        // No chat, agent or eval key names one, and none needs a limit.
        assert_eq!(c.chat_aliases(), ["agent-main"]);
        let before = Config::parse(GOOD).unwrap().missing_inference().len();
        assert_eq!(c.missing_inference().len(), before);
        assert!(!c.channel_aliases().contains_key("voice-in"));
        // The voice is the operator's: needed with voice-out, refused
        // without it, and held to plain characters.
        for (bad, why) in [
            (format!("{GOOD}voice-out = \"kokoro\"\n"), "needs a voice"),
            (
                format!("{GOOD}voice-in = \"whisper\"\n\n[voice]\nname = \"af_heart\"\n"),
                "[voice] is for the voice-out alias",
            ),
            (
                format!("{GOOD}voice-out = \"kokoro\"\n\n[voice]\nname = \"\"\n"),
                "voice.name must be",
            ),
            (
                format!("{GOOD}voice-out = \"kokoro\"\n\n[voice]\nname = \"a b\"\n"),
                "voice.name must be",
            ),
            (
                format!(
                    "{GOOD}voice-out = \"kokoro\"\n\n[voice]\nname = \"{}\"\n",
                    "a".repeat(VOICE_NAME_MAX + 1)
                ),
                "voice.name must be",
            ),
            (
                format!("{both}\n[context]\nvoice-in = 4096\n"),
                "a voice alias takes no context limit",
            ),
            (
                format!("{GOOD}voice-out = \"kokoro\"\n\n[voice]\nname = \"x\"\nspeed = 2\n"),
                "not valid",
            ),
        ] {
            let e = format!("{:#}", Config::parse(&bad).unwrap_err());
            assert!(e.contains(why), "{why}: {e}");
        }
    }

    #[test]
    fn stub_mode_needs_nothing_and_knows_its_stand_ins_limits() {
        let c = Config::new(crate::init::STUB_URL, "stub-model");
        assert!(c.missing_inference().is_empty());
        let limits = c.context_limits();
        assert_eq!(limits["agent-main"], 32768);
        assert_eq!((limits["sesh-embed"], limits["sesh-vision"]), (512, 8192));
        // A real install with no limits gives the gateway none.
        assert!(Config::parse(GOOD).unwrap().context_limits().is_empty());
    }

    #[test]
    fn a_context_limit_is_for_an_alias_there_is_and_within_bounds() {
        for (bad, why) in [
            ("[context]\nother = 4096\n", "no alias other"),
            ("[context]\nagent-main = 100\n", "256 to 4000000"),
            ("[context]\nagent-main = 5000000\n", "256 to 4000000"),
        ] {
            let e = Config::parse(&format!("{GOOD}\n{bad}"))
                .unwrap_err()
                .to_string();
            assert!(e.contains(why), "{bad}: {e}");
        }
        // sesh-vision may have a limit without being named: it exists.
        Config::parse(&format!("{GOOD}\n[context]\nsesh-vision = 4096\n")).unwrap();
    }

    #[test]
    fn round_trips() {
        let c = Config::new("http://h:1/v1", "m");
        assert_eq!(Config::parse(&c.to_toml().unwrap()).unwrap(), c);
    }

    #[test]
    fn rejects_unknown_keys() {
        let bad = format!("{GOOD}\n[extra]\nx = 1\n");
        assert!(Config::parse(&bad).is_err());
    }

    /// specs/083 (#198): SearXNG's way out opens only its engines' domains,
    /// each engine's hosts reduced to the domain a person registers.
    #[test]
    fn searxng_reaches_only_its_engines_domains() {
        let c = Config::parse(GOOD).unwrap();
        assert_eq!(
            c.searxng.domains(),
            ["brave.com", "duckduckgo.com", "wikipedia.org"]
        );
        let mine = Searxng {
            engines: vec![
                "mojeek".into(),
                "duckduckgo".into(),
                "duckduckgo images".into(),
            ],
        };
        assert_eq!(mine.domains(), ["duckduckgo.com", "mojeek.com"]);
        // Every engine the list names a host for has a domain to open.
        for (name, _) in known_engines() {
            let one = Searxng {
                engines: vec![name.to_string()],
            };
            if engine_hosts(name).next().is_some() {
                assert!(!one.domains().is_empty(), "{name}");
                assert!(one.validate().is_ok(), "{name}");
                // And the proxy takes each one.
                let mut args = vec!["3128".to_string()];
                args.extend(one.domains().into_iter().map(|d| format!("public:{d}")));
                assert!(
                    sesh_gateway::proxy::parse(&args).is_ok(),
                    "{name}: {args:?}"
                );
            } else {
                assert!(one.validate().is_err(), "{name}");
            }
        }
        assert!(
            SEARXNG_NOTE.contains("only those engines'\n# domains"),
            "{SEARXNG_NOTE}"
        );
    }

    /// Threat model F32: the operator picks SearXNG's engines; only names
    /// the pinned SearXNG ships are taken, and the file says where they are.
    #[test]
    fn searxng_engines_are_configurable_and_checked() {
        let c = Config::parse(GOOD).unwrap();
        assert_eq!(c.searxng.engines, ["duckduckgo", "brave", "wikipedia"]);
        let toml = c.to_toml().unwrap();
        assert!(
            toml.contains(&format!("{ENGINES_DOC}, and every name")),
            "{toml}"
        );
        assert!(toml.contains("deploy/searxng/engines.txt"), "{toml}");
        assert!(toml.contains("\n[searxng]\nengines = ["), "{toml}");
        assert_eq!(Config::parse(&toml).unwrap(), c);
        let mine = Config::parse(&format!(
            "{GOOD}\n[searxng]\nengines = [\"mojeek\", \"duckduckgo images\"]\n"
        ))
        .unwrap();
        assert_eq!(mine.searxng.engines, ["mojeek", "duckduckgo images"]);
        let many = format!(
            "engines = [{}]",
            vec!["\"duckduckgo\""; MAX_ENGINES + 1].join(", ")
        );
        for (bad, why) in [
            ("engines = []", "1 to 20 engines"),
            (many.as_str(), "1 to 20 engines"),
            ("engines = [\"brave\", \"brave\"]", "\"brave\" twice"),
            ("engines = [\"Brave\"]", "no engine named \"Brave\""),
            ("engines = [\"google\\nx\"]", "no engine named"),
            // specs/083: an engine that names no host has no domain to open.
            ("engines = [\"Torznab EZTV\"]", "names no host"),
            ("other = 1", "unknown field"),
        ] {
            let e = format!(
                "{:#}",
                Config::parse(&format!("{GOOD}\n[searxng]\n{bad}\n")).unwrap_err()
            );
            assert!(e.contains(why), "{bad}: {e}");
        }
        let e = Config::parse(&format!("{GOOD}\n[searxng]\nengines = [\"nope\"]\n"))
            .unwrap_err()
            .to_string();
        assert!(e.contains(ENGINES_DOC) && e.contains("engines.txt"), "{e}");
    }

    #[test]
    fn requires_agent_main() {
        let bad = GOOD.replace("agent-main", "other");
        assert!(Config::parse(&bad).is_err());
    }

    #[test]
    fn rejects_bad_values() {
        for (from, to) in [
            ("http://192.168.1.20:11434/v1", "ftp://x"),
            ("http://192.168.1.20:11434/v1", "http://litellm:4000/v1"),
            ("agent-main", "Agent_Main"),
            ("\"qwen3\"", "\" \""),
        ] {
            assert!(Config::parse(&GOOD.replace(from, to)).is_err(), "{to}");
        }
        let mut c = Config::new("http://h/v1", "m");
        c.inference.timeout_secs = 0;
        assert!(c.validate().is_err());
        c.inference.timeout_secs = 10;
        c.inference.api_key_env = Some("NOT A NAME".into());
        assert!(c.validate().is_err());
        c.inference.api_key_env = None;
        c.ports.router = c.ports.webui;
        assert!(c.validate().is_err());
    }
}
