//! Voice in the chat (specs/095, ADR 0091): Open WebUI's speech goes
//! through the alias router to the inference server, under the two voice
//! aliases, with a router key of its own. This is the CLI's only module
//! that names Open WebUI's audio settings: what `sesh up` writes
//! (`compose/voice.yaml`, only while a voice alias is set), what
//! `deploy/compose.yaml` sets whether or not voice is on ([`ALWAYS`]),
//! and what `sesh doctor` reads back. The gateway handles no audio.

use anyhow::{Result, bail};
use serde_json::Value;

use crate::config::Config;
use crate::host::http::Http;

/// The generated Compose file, beside `compose.yaml`.
pub const FILE: &str = "voice.yaml";

/// The router, as Open WebUI reaches it: the address its chat uses.
pub const ROUTER_BASE: &str = "http://litellm:4000/v1";

/// The router's label for the voice key.
pub const KEY_LABEL: &str = "open-webui-voice";

/// Open WebUI's name for an OpenAI-compatible speech engine.
pub const ENGINE: &str = "openai";

/// Where the doctor reads a voice setting back.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Read {
    /// A default user permission, `section.key`.
    Permission(&'static str),
    /// A JSON pointer into `/api/config`, as the admin sees it.
    Config(&'static str),
}

/// One Open WebUI setting sesh sets for voice whether or not a voice
/// alias is set (specs/095 FR-013, FR-014).
#[derive(Debug, Clone, Copy)]
pub struct Setting {
    pub env: &'static str,
    /// The value in `deploy/compose.yaml`.
    pub value: &'static str,
    /// Where each part is read back, and that it reads `false`.
    pub off: &'static [Read],
    pub reason: &'static str,
}

/// The two controls in a person's own audio settings that would move
/// speech to their browser (Open WebUI's ids for them).
#[cfg(test)]
pub const HIDDEN_CONTROLS: [&str; 2] = [
    "settings.speech_to_text_engine",
    "settings.text_to_speech_engine",
];

pub const ALWAYS: &[Setting] = &[
    Setting {
        env: "USER_PERMISSIONS_CHAT_CALL",
        value: "False",
        off: &[Read::Permission("chat.call")],
        reason: "in a hands-free call whatever the microphone hears is sent as the person's message",
    },
    Setting {
        env: "UI_VISIBILITY",
        value: r#"{"settings.speech_to_text_engine": false, "settings.text_to_speech_engine": false}"#,
        off: &[
            Read::Config("/ui/visibility/settings.speech_to_text_engine"),
            Read::Config("/ui/visibility/settings.text_to_speech_engine"),
        ],
        reason: "a person's settings would offer the browser's own recogniser and voices",
    },
];

/// Each [`ALWAYS`] setting the running Open WebUI doesn't report as set.
pub fn always_problems(config: &Value, permissions: &Value) -> Vec<String> {
    let mut out = vec![];
    for s in ALWAYS {
        for read in s.off {
            let value = match read {
                Read::Permission(path) => {
                    permissions.pointer(&format!("/{}", path.replace('.', "/")))
                }
                Read::Config(pointer) => config.pointer(pointer),
            };
            match value {
                Some(Value::Bool(false)) => {}
                None => out.push(format!("can't read {} (an Open WebUI upgrade?)", s.env)),
                Some(_) => out.push(format!(
                    "{} isn't set to {} (specs/095: {})",
                    s.env, s.value, s.reason
                )),
            }
        }
    }
    out.dedup();
    out
}

/// Every variable [`environment`] can set, for the switch list.
pub const VARIABLES: [&str; 10] = [
    "AUDIO_STT_ENGINE",
    "AUDIO_STT_MODEL",
    "AUDIO_STT_OPENAI_API_BASE_URL",
    "AUDIO_STT_OPENAI_API_KEY",
    "AUDIO_TTS_ENGINE",
    "AUDIO_TTS_MODEL",
    "AUDIO_TTS_VOICE",
    "AUDIO_TTS_OPENAI_API_BASE_URL",
    "AUDIO_TTS_OPENAI_API_KEY",
    "AUDIO_TTS_OPENAI_PARAMS",
];

/// What Open WebUI's environment holds for speech: each variable and its
/// value, in order. Empty with no voice alias. The key is Compose's
/// variable, never a value.
pub fn environment(config: &Config) -> Vec<(&'static str, String)> {
    let key = format!("${{{}:-pending}}", crate::secrets::VOICE_ROUTER_KEY);
    let mut out = vec![];
    if config.aliases.contains_key(sesh_core::VOICE_IN) {
        out.push(("AUDIO_STT_ENGINE", ENGINE.to_string()));
        out.push(("AUDIO_STT_MODEL", sesh_core::VOICE_IN.to_string()));
        out.push(("AUDIO_STT_OPENAI_API_BASE_URL", ROUTER_BASE.to_string()));
        out.push(("AUDIO_STT_OPENAI_API_KEY", key.clone()));
    }
    if let Some(name) = config.voice_name() {
        out.push(("AUDIO_TTS_ENGINE", ENGINE.to_string()));
        out.push(("AUDIO_TTS_MODEL", sesh_core::VOICE_OUT.to_string()));
        out.push(("AUDIO_TTS_VOICE", name.to_string()));
        out.push(("AUDIO_TTS_OPENAI_API_BASE_URL", ROUTER_BASE.to_string()));
        out.push(("AUDIO_TTS_OPENAI_API_KEY", key));
        // Laid over every request, so a voice a person's own settings
        // name is never sent (FR-010): one install has one voice.
        out.push((
            "AUDIO_TTS_OPENAI_PARAMS",
            format!("{{\"voice\": \"{name}\"}}"),
        ));
    }
    debug_assert!(out.iter().all(|(name, _)| VARIABLES.contains(name)));
    out
}

/// `compose/voice.yaml`, or `None` with no voice alias (specs/095
/// FR-011). Pure.
pub fn overlay(config: &Config) -> Option<String> {
    let env = environment(config);
    if env.is_empty() {
        return None;
    }
    let mut out = String::from(
        "# Written by `sesh up` (specs/095): Open WebUI's speech goes through the\n# router's voice aliases, with a key of its own. Removed when no voice\n# alias is set.\nservices:\n  open-webui:\n    environment:\n",
    );
    for (name, value) in env {
        // Single quotes: a value is a name, an address, Compose's
        // variable or the one JSON object, and holds no quote of its own.
        out.push_str(&format!("      {name}: '{value}'\n"));
    }
    Some(out)
}

/// What the running Open WebUI reports for speech, as its admin: the
/// engine, model, voice and address of each side, and never a key.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Reported {
    pub stt_engine: String,
    pub stt_model: String,
    pub stt_base: String,
    pub tts_engine: String,
    pub tts_model: String,
    pub tts_voice: String,
    pub tts_base: String,
    /// The voice laid over every request.
    pub tts_pinned_voice: String,
}

/// Reads [`Reported`] from Open WebUI's admin audio settings. Only the
/// named fields are taken: the answer holds the keys too, and they stop
/// here.
pub fn reported(http: &dyn Http, base: &str, token: &str) -> Result<Reported> {
    let r = http.get(&format!("{base}/api/v1/audio/config"), Some(token))?;
    if r.status != 200 {
        bail!("Open WebUI answered {} to its audio settings", r.status);
    }
    let text = |pointer: &str| {
        r.body
            .pointer(pointer)
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_string()
    };
    Ok(Reported {
        stt_engine: text("/stt/ENGINE"),
        stt_model: text("/stt/MODEL"),
        stt_base: text("/stt/OPENAI_API_BASE_URL"),
        tts_engine: text("/tts/ENGINE"),
        tts_model: text("/tts/MODEL"),
        tts_voice: text("/tts/VOICE"),
        tts_base: text("/tts/OPENAI_API_BASE_URL"),
        tts_pinned_voice: text("/tts/OPENAI_PARAMS/voice"),
    })
}

/// Each way what Open WebUI reports differs from what `sesh.toml` asks
/// (specs/095 FR-009, FR-010).
pub fn differences(config: &Config, r: &Reported) -> Vec<String> {
    let mut out = vec![];
    let mut want = |what: &str, got: &str, want: &str| {
        if got != want {
            out.push(format!("Open WebUI's {what} is {got:?}, not {want:?}"));
        }
    };
    if config.aliases.contains_key(sesh_core::VOICE_IN) {
        want("speech-to-text engine", &r.stt_engine, ENGINE);
        want("speech-to-text model", &r.stt_model, sesh_core::VOICE_IN);
        want("speech-to-text address", &r.stt_base, ROUTER_BASE);
    }
    if let Some(name) = config.voice_name() {
        want("text-to-speech engine", &r.tts_engine, ENGINE);
        want("text-to-speech model", &r.tts_model, sesh_core::VOICE_OUT);
        want("text-to-speech voice", &r.tts_voice, name);
        want("text-to-speech address", &r.tts_base, ROUTER_BASE);
        want("pinned voice", &r.tts_pinned_voice, name);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::host::fake::FakeHttp;
    use serde_json::json;

    fn config(voice_in: bool, voice_out: bool) -> Config {
        let mut c = Config::new("http://srv/v1", "main");
        if voice_in {
            c.aliases
                .insert(sesh_core::VOICE_IN.into(), "whisper".into());
        }
        if voice_out {
            c.aliases
                .insert(sesh_core::VOICE_OUT.into(), "kokoro".into());
            c.voice = Some(crate::config::Voice {
                name: "af_heart".into(),
            });
        }
        c
    }

    #[test]
    fn there_is_no_overlay_without_a_voice_alias() {
        // specs/095 FR-011.
        assert_eq!(overlay(&config(false, false)), None);
    }

    #[test]
    fn the_overlay_sets_each_side_only_when_its_alias_is_set() {
        // specs/095 FR-009, FR-010.
        let both = overlay(&config(true, true)).unwrap();
        for line in [
            "      AUDIO_STT_ENGINE: 'openai'\n",
            "      AUDIO_STT_MODEL: 'voice-in'\n",
            "      AUDIO_STT_OPENAI_API_BASE_URL: 'http://litellm:4000/v1'\n",
            "      AUDIO_STT_OPENAI_API_KEY: '${VOICE_ROUTER_KEY:-pending}'\n",
            "      AUDIO_TTS_ENGINE: 'openai'\n",
            "      AUDIO_TTS_MODEL: 'voice-out'\n",
            "      AUDIO_TTS_VOICE: 'af_heart'\n",
            "      AUDIO_TTS_OPENAI_API_BASE_URL: 'http://litellm:4000/v1'\n",
            "      AUDIO_TTS_OPENAI_API_KEY: '${VOICE_ROUTER_KEY:-pending}'\n",
            "      AUDIO_TTS_OPENAI_PARAMS: '{\"voice\": \"af_heart\"}'\n",
        ] {
            assert!(both.contains(line), "{line} missing from\n{both}");
        }
        let set: Vec<&str> = environment(&config(true, true))
            .iter()
            .map(|(name, _)| *name)
            .collect();
        assert_eq!(set, VARIABLES);
        assert!(both.starts_with("# Written by `sesh up`"));
        assert!(both.contains("\nservices:\n  open-webui:\n    environment:\n"));
        let only_in = overlay(&config(true, false)).unwrap();
        assert!(only_in.contains("AUDIO_STT_ENGINE") && !only_in.contains("AUDIO_TTS_"));
        let only_out = overlay(&config(false, true)).unwrap();
        assert!(only_out.contains("AUDIO_TTS_ENGINE") && !only_out.contains("AUDIO_STT_"));
    }

    #[test]
    fn the_overlays_only_variable_is_the_voice_key_and_it_names_no_model() {
        // FR-011, and principle IX: the alias, never the model behind it.
        let y = overlay(&config(true, true)).unwrap();
        for part in y.split("${").skip(1) {
            assert!(part.starts_with("VOICE_ROUTER_KEY:-pending}"), "{part}");
        }
        assert!(!y.contains("whisper") && !y.contains("kokoro"), "{y}");
        let row = crate::secrets::secret(crate::secrets::VOICE_ROUTER_KEY).unwrap();
        assert_eq!(row.readers, &["open-webui"]);
    }

    #[test]
    fn the_settings_that_are_always_set_are_in_the_compose_file() {
        // FR-013, FR-014: whether or not voice is on.
        let yaml = crate::up::compose::COMPOSE_YAML;
        for s in ALWAYS {
            let quoted = if s.value.starts_with('{') {
                format!("      {}: '{}'\n", s.env, s.value)
            } else {
                format!("      {}: \"{}\"\n", s.env, s.value)
            };
            assert!(yaml.contains(&quoted), "{quoted}");
        }
        let visibility: Value = serde_json::from_str(ALWAYS[1].value).unwrap();
        for id in HIDDEN_CONTROLS {
            assert_eq!(visibility[id], json!(false), "{id}");
        }
    }

    #[test]
    fn a_setting_open_webui_does_not_report_as_off_is_a_problem() {
        let permissions = json!({"chat": {"call": false}});
        let ui = json!({"ui": {"visibility": {
            "settings.speech_to_text_engine": false,
            "settings.text_to_speech_engine": false,
        }}});
        assert!(always_problems(&ui, &permissions).is_empty());
        let on = always_problems(&ui, &json!({"chat": {"call": true}}));
        assert_eq!(on.len(), 1, "{on:?}");
        assert!(on[0].starts_with("USER_PERMISSIONS_CHAT_CALL isn't set"));
        let unread = always_problems(&json!({}), &permissions);
        assert_eq!(
            unread,
            vec!["can't read UI_VISIBILITY (an Open WebUI upgrade?)"]
        );
    }

    #[test]
    fn what_open_webui_reports_is_read_without_its_keys() {
        // FR-016: the doctor prints no key.
        let http = FakeHttp::new(|_, url, _| {
            assert_eq!(url, "http://w/api/v1/audio/config");
            (
                200,
                json!({
                    "stt": {"ENGINE": "openai", "MODEL": "voice-in",
                        "OPENAI_API_BASE_URL": "http://litellm:4000/v1",
                        "OPENAI_API_KEY": "sk-voice"},
                    "tts": {"ENGINE": "openai", "MODEL": "voice-out", "VOICE": "af_heart",
                        "OPENAI_API_BASE_URL": "http://litellm:4000/v1",
                        "OPENAI_API_KEY": "sk-voice",
                        "OPENAI_PARAMS": {"voice": "af_heart"}},
                }),
            )
        });
        let r = reported(&http, "http://w", "t").unwrap();
        assert!(!format!("{r:?}").contains("sk-voice"));
        assert!(differences(&config(true, true), &r).is_empty());
        // A side that isn't set isn't compared.
        assert!(differences(&config(false, false), &Reported::default()).is_empty());
        let wrong = Reported {
            tts_pinned_voice: "alloy".into(),
            ..r
        };
        assert_eq!(
            differences(&config(true, true), &wrong),
            vec!["Open WebUI's pinned voice is \"alloy\", not \"af_heart\""]
        );
    }
}
