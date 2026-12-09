//! The keys the core's seams hold (specs/037; ADR 0029): each agent
//! runtime's API key, to ask it for a background run, and each person's
//! Open WebUI chat key, to post into their chats as them. `sesh up` gives
//! them in the gateway's environment by name; nothing here logs one or
//! returns one to an agent, and a key is found only under its own name
//! (L-SEC-033).

use std::collections::HashMap;

pub enum Keys {
    /// From the gateway's environment, read when asked.
    Env,
    /// Given by a test.
    Fixed {
        runtime: HashMap<String, String>,
        chat: HashMap<String, String>,
    },
}

fn env(k: &str) -> Option<String> {
    std::env::var(k).ok().filter(|v| !v.is_empty())
}

impl Keys {
    pub fn fixed(runtime: &[(&str, &str)], chat: &[(&str, &str)]) -> Keys {
        let map = |v: &[(&str, &str)]| {
            v.iter()
                .map(|(k, v)| (k.to_string(), v.to_string()))
                .collect()
        };
        Keys::Fixed {
            runtime: map(runtime),
            chat: map(chat),
        }
    }

    /// The API key `agent`'s runtime requires.
    pub fn runtime(&self, agent: &str) -> Option<String> {
        match self {
            Keys::Env => env(&sesh_core::util::runtime_key_env(agent)),
            Keys::Fixed { runtime, .. } => runtime.get(agent).cloned(),
        }
    }

    /// `owner`'s chat key. The owner comes from a run, never from an
    /// action's arguments.
    pub fn chat(&self, owner: &str) -> Option<String> {
        match self {
            Keys::Env => env(&sesh_core::util::chat_key_env(owner)),
            Keys::Fixed { chat, .. } => chat.get(owner).cloned(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_key_is_found_only_under_its_own_name() {
        // L-SEC-033 (the gateway's half)
        let k = Keys::fixed(&[("a1", "rk-1")], &[("ana", "ck-ana"), ("ben", "ck-ben")]);
        assert_eq!(k.runtime("a1").as_deref(), Some("rk-1"));
        assert_eq!(k.runtime("b1"), None);
        assert_eq!(k.chat("ana").as_deref(), Some("ck-ana"));
        assert_eq!(k.chat("a1"), None, "an agent's name is not an owner's");
        let name = sesh_core::util::chat_key_env("keys-test-nobody");
        assert_eq!(name, "SESH_CHAT_KEY_KEYS_TEST_NOBODY");
        assert_eq!(Keys::Env.chat("keys-test-nobody"), None);
        assert_eq!(Keys::Env.runtime("keys-test-nobody"), None);
    }
}
