//! The inference stack (specs/025, ADR 0032): TEST-ONLY. In stub
//! mode, `SESH_INFERENCE_STACK` names the aliases served by tiny real models
//! (`deploy/inference.Dockerfile`, `deploy/compose.inference.yaml`) through the
//! router, in place of or beside the stub. It is never part of a
//! household's stack: outside stub mode and in the strict stack it is
//! refused.

use anyhow::{Result, bail};

pub const ENV: &str = "SESH_INFERENCE_STACK";
pub const SERVICE: &str = sesh_core::layout::INFERENCE_SERVICE;
pub const COMPOSE_FILE: &str = "compose.inference.yaml";
pub const COMPOSE_INFERENCE_YAML: &str = include_str!("../../../deploy/compose.inference.yaml");

/// One tiny model: the alias it serves and how the router reaches it
/// (specs/025 research.md R2, R3).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Model {
    pub alias: &'static str,
    pub port: u16,
    /// The router's provider prefix: `hosted_vllm` carries a rerank call
    /// to an OpenAI-style server; `openai` the rest.
    pub provider: &'static str,
    /// The router's `model_info.mode`, for calls that aren't chats.
    pub mode: Option<&'static str>,
    pub name: &'static str,
}

pub const MODELS: [Model; 4] = [
    Model {
        alias: "agent-main",
        port: 8001,
        provider: "openai",
        mode: None,
        name: "test-chat",
    },
    Model {
        alias: "sesh-embed",
        port: 8002,
        provider: "openai",
        mode: Some("embedding"),
        name: "test-embed",
    },
    Model {
        alias: "sesh-rerank",
        port: 8003,
        provider: "hosted_vllm",
        mode: Some("rerank"),
        name: "test-rerank",
    },
    Model {
        // The chat model also takes images: one model, two aliases.
        alias: "sesh-vision",
        port: 8001,
        provider: "openai",
        mode: None,
        name: "test-chat",
    },
];

/// The tiny embedding model (multilingual-e5-small), as the router names
/// it, with what a model of its family needs said in the settings: its
/// vector size, and the text it expects before a question and a passage.
/// Its similarities are the ones sesh's defaults were measured with
/// (specs/011 research.md R2), so the thresholds stay the defaults.
pub const EMBED_MODEL: &str = "test-embed";
pub const EMBED_DIMENSIONS: u32 = 384;
pub const EMBED_PREFIXES: (&str, &str) = ("query: ", "passage: ");

/// The tiny models a value of `SESH_INFERENCE_STACK` selects: none when unset or
/// empty, all four aliases for `all`, otherwise the listed ones.
pub fn parse(value: Option<&str>) -> Result<Vec<Model>> {
    let v = value.unwrap_or("").trim();
    if v.is_empty() {
        return Ok(vec![]);
    }
    if v == "all" {
        return Ok(MODELS.to_vec());
    }
    let mut out = vec![];
    for name in v.split(',').map(str::trim).filter(|n| !n.is_empty()) {
        let Some(m) = MODELS.iter().find(|m| m.alias == name) else {
            bail!(
                "{ENV}: {name:?} isn't served by the inference stack (choose from {}, or all)",
                MODELS.map(|m| m.alias).join(", ")
            );
        };
        if !out.contains(m) {
            out.push(*m);
        }
    }
    Ok(out)
}

/// What `SESH_INFERENCE_STACK` selects for this stack. It is refused outside stub
/// mode and in the strict stack, which is the household's shape
/// (specs/025 FR-011).
pub fn selected_for(value: Option<&str>, stub: bool, strict: bool) -> Result<Vec<Model>> {
    let models = parse(value)?;
    if models.is_empty() {
        return Ok(models);
    }
    if !stub {
        bail!("{ENV} is for tests: it works only in stub mode, never in a household's stack");
    }
    if strict {
        bail!(
            "{ENV} can't be used with SESH_STUB_STRICT=1: the strict stack has no test-only parts"
        );
    }
    Ok(models)
}

pub fn selected(config: &crate::config::Config) -> Result<Vec<Model>> {
    selected_for(
        std::env::var(ENV).ok().as_deref(),
        crate::init::is_stub(config),
        crate::up::compose::strict(),
    )
}

/// The router's address for a tiny model.
pub fn api_base(m: &Model) -> String {
    format!("http://{SERVICE}:{}/v1", m.port)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The tokens a chat reply that names no limit of its own may run to
    /// on the test image's chat model: `-n` on its line in `start.sh`.
    pub(crate) fn chat_reply_default_limit(start_sh: &str) -> Option<u32> {
        let line = start_sh
            .lines()
            .find(|l| !l.trim_start().starts_with('#') && l.contains("SmolVLM-256M-Instruct"))?;
        let mut words = line.split_whitespace();
        words.find(|w| *w == "-n")?;
        words.next()?.parse().ok()
    }

    /// A runaway reply on the tiny chat model can't outlast the tests'
    /// timeouts: the image gives chat replies a default limit, above
    /// every `max_tokens` the inference tests send (at most 64) and what
    /// an agent's turn needs (a few hundred).
    #[test]
    fn chat_replies_have_a_default_limit() {
        let script = include_str!("../../../deploy/inference/start.sh");
        let n = chat_reply_default_limit(script).expect("the chat model's line sets -n");
        assert!((512..=2048).contains(&n), "-n {n}");
        assert_eq!(
            chat_reply_default_limit("$S -m x/SmolVLM-256M-Instruct.gguf -c 8"),
            None
        );
    }

    #[test]
    fn unset_selects_nothing_and_all_selects_the_four() {
        assert!(parse(None).unwrap().is_empty());
        assert!(parse(Some("  ")).unwrap().is_empty());
        let all = parse(Some("all")).unwrap();
        assert_eq!(
            all.iter().map(|m| m.alias).collect::<Vec<_>>(),
            ["agent-main", "sesh-embed", "sesh-rerank", "sesh-vision"]
        );
    }

    #[test]
    fn a_list_selects_those_aliases_once_each() {
        let some = parse(Some("sesh-rerank, sesh-embed,sesh-rerank")).unwrap();
        assert_eq!(
            some.iter().map(|m| m.alias).collect::<Vec<_>>(),
            ["sesh-rerank", "sesh-embed"]
        );
    }

    #[test]
    fn an_unknown_alias_is_refused() {
        let e = parse(Some("sesh-embed,agent-small"))
            .unwrap_err()
            .to_string();
        assert!(
            e.contains("agent-small") && e.contains("sesh-vision"),
            "{e}"
        );
    }

    #[test]
    fn refused_outside_stub_mode_and_in_the_strict_stack() {
        // specs/025 FR-011: never in a household's shape.
        assert!(selected_for(Some("all"), true, false).is_ok());
        let e = selected_for(Some("all"), false, false).unwrap_err();
        assert!(e.to_string().contains("stub mode"), "{e}");
        let e = selected_for(Some("sesh-embed"), true, true).unwrap_err();
        assert!(e.to_string().contains("SESH_STUB_STRICT"), "{e}");
        // Unset is always fine.
        assert!(selected_for(None, false, true).unwrap().is_empty());
    }

    #[test]
    fn each_job_has_its_port_and_the_rerank_one_its_provider() {
        // Chat and vision are one model on one port.
        let mut ports: Vec<u16> = MODELS.iter().map(|m| m.port).collect();
        ports.sort_unstable();
        ports.dedup();
        assert_eq!(ports, [8001, 8002, 8003]);
        let port = |a: &str| MODELS.iter().find(|m| m.alias == a).unwrap().port;
        assert_eq!(port("agent-main"), port("sesh-vision"));
        let rr = MODELS.iter().find(|m| m.alias == "sesh-rerank").unwrap();
        assert_eq!((rr.provider, rr.mode), ("hosted_vllm", Some("rerank")));
        assert_eq!(api_base(rr), "http://inference:8003/v1");
        // The layout's ports are the models' ports.
        assert_eq!(
            ports,
            sesh_core::layout::INFERENCE_PORTS,
            "layout.rs and inference_stack.rs disagree"
        );
    }

    #[test]
    fn the_overlay_names_the_service_its_network_and_a_memory_cap() {
        // specs/025 FR-012, FR-013: one internal network with the router,
        // no published port, at most 3 GB.
        let y = COMPOSE_INFERENCE_YAML;
        assert!(y.contains("  inference:") && y.contains("image: sesh-inference:dev"));
        assert!(y.contains("  inference:\n    internal: true"), "{y}");
        assert!(!y.contains("ports:"), "no port is published");
        assert!(y.contains("read_only: true") && y.contains("cap_drop: [ALL]"));
        let mem = y
            .lines()
            .find_map(|l| l.trim().strip_prefix("mem_limit: "))
            .expect("a memory limit");
        let gb: f64 = mem.trim_end_matches('g').parse().expect("in g");
        assert!(gb <= 3.0, "specs/025 FR-013: {mem}");
    }

    #[test]
    fn nothing_of_it_is_in_the_household_files() {
        // specs/025 FR-011, SC-004.
        for (name, y) in [
            ("compose.yaml", crate::up::COMPOSE_YAML),
            ("compose.stub.yaml", crate::up::COMPOSE_STUB_YAML),
            ("compose.relax.yaml", crate::up::COMPOSE_RELAX_YAML),
        ] {
            for mark in ["sesh-inference", "compose.inference", ENV, "\n  inference:"] {
                assert!(
                    !y.contains(mark),
                    "{name} names the inference stack ({mark})"
                );
            }
        }
    }
}
