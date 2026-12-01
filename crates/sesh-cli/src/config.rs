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
}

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

/// Whether a URL's host is this machine (a phone can't open it).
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
        }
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
        Ok(toml::to_string_pretty(self)?)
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
    /// (specs/026 research R2). Client keys are limited to these.
    pub fn chat_aliases(&self) -> Vec<String> {
        self.aliases
            .keys()
            .filter(|a| !sesh_core::is_channel_alias(a))
            .cloned()
            .collect()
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

    pub fn validate(&self) -> Result<()> {
        // specs/027: nothing in sesh knows a model's vector size.
        if self.aliases.contains_key("sesh-embed") && self.gateway.search.dimensions.is_none() {
            bail!(
                "aliases.sesh-embed names an embedding model: set dimensions under [gateway.search] to its vector size"
            );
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
        self.gateway.validate()?;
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
    fn parses_with_defaults() {
        let c = Config::parse(GOOD).unwrap();
        assert_eq!(c.inference.timeout_secs, 120);
        assert_eq!(c.ports, Ports::default());
        assert_eq!(c.aliases["agent-main"], "qwen3");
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
