//! The two kinds of key a scheduled run needs (specs/022 research R1, R3;
//! ADR 0029), which only the gateway holds: each agent runtime's API key,
//! to start a run, and each person's Open WebUI chat key, to post its
//! result into their chats. `sesh up` passes them in the gateway's
//! environment from `secrets.env`; nothing here logs or returns one to an
//! agent.

use std::collections::HashMap;

pub enum Keys {
    /// From the gateway's environment, read when asked.
    Env,
    /// For tests.
    Fixed {
        runtime: HashMap<String, String>,
        chat: HashMap<String, String>,
    },
}

fn env(k: &str) -> Option<String> {
    std::env::var(k).ok().filter(|v| !v.is_empty())
}

impl Keys {
    pub fn fixed(runtime: &[(&str, &str)], chat: &[(&str, &str)]) -> Self {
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

    /// The API key `agent`'s runtime requires, if the gateway was given it.
    pub fn runtime(&self, agent: &str) -> Option<String> {
        match self {
            Keys::Env => env(&sesh_core::util::runtime_key_env(agent)),
            Keys::Fixed { runtime, .. } => runtime.get(agent).cloned(),
        }
    }

    /// `owner`'s chat key, if one was issued. The owner always comes from
    /// a schedule or an agent's record, never from a call's arguments.
    pub fn chat(&self, owner: &str) -> Option<String> {
        match self {
            Keys::Env => env(&sesh_core::util::chat_key_env(owner)),
            Keys::Fixed { chat, .. } => chat.get(owner).cloned(),
        }
    }
}

impl Default for Keys {
    fn default() -> Self {
        Keys::Fixed {
            runtime: HashMap::new(),
            chat: HashMap::new(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_key_is_found_only_under_its_own_name() {
        let k = Keys::fixed(
            &[("anabot", "rk-1")],
            &[("ana", "sk-ana"), ("ben", "sk-ben")],
        );
        assert_eq!(k.runtime("anabot").as_deref(), Some("rk-1"));
        assert_eq!(k.runtime("benbot"), None);
        assert_eq!(k.chat("ana").as_deref(), Some("sk-ana"));
        assert_eq!(k.chat("ben").as_deref(), Some("sk-ben"));
        assert_eq!(k.chat("anabot"), None, "an agent's name is not an owner's");
        assert_eq!(Keys::default().chat("ana"), None);
    }

    #[test]
    fn the_environments_names_are_the_ones_sesh_up_writes() {
        // An empty value is no key: `${NAME:-}` before one is issued.
        let name = sesh_core::util::chat_key_env("keys-test-nobody");
        assert_eq!(name, "SESH_CHAT_KEY_KEYS_TEST_NOBODY");
        assert_eq!(Keys::Env.chat("keys-test-nobody"), None);
        assert_eq!(Keys::Env.runtime("keys-test-nobody"), None);
    }
}
