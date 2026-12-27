//! The keys the core's seams hold (specs/037; ADR 0029): each agent
//! runtime's API key, to ask it for a turn. `sesh up` gives them in the
//! gateway's environment by name; nothing here logs one or returns one to
//! an agent, and a key is found only under its own name (L-SEC-033).

use std::collections::HashMap;

pub enum Keys {
    /// From the gateway's environment, read when asked.
    Env,
    /// Given by a test.
    Fixed { runtime: HashMap<String, String> },
}

fn env(k: &str) -> Option<String> {
    std::env::var(k).ok().filter(|v| !v.is_empty())
}

impl Keys {
    pub fn fixed(runtime: &[(&str, &str)]) -> Keys {
        Keys::Fixed {
            runtime: runtime
                .iter()
                .map(|(k, v)| (k.to_string(), v.to_string()))
                .collect(),
        }
    }

    /// The API key `agent`'s runtime requires.
    pub fn runtime(&self, agent: &str) -> Option<String> {
        match self {
            Keys::Env => env(&sesh_core::util::runtime_key_env(agent)),
            Keys::Fixed { runtime } => runtime.get(agent).cloned(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_key_is_found_only_under_its_own_name() {
        // L-SEC-033 (the gateway's half)
        let k = Keys::fixed(&[("a1", "rk-1")]);
        assert_eq!(k.runtime("a1").as_deref(), Some("rk-1"));
        assert_eq!(k.runtime("b1"), None);
        assert_eq!(Keys::Env.runtime("keys-test-nobody"), None);
    }
}
