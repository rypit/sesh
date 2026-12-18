//! `voice` (specs/095 FR-016, ADR 0091): with a voice alias set, each
//! one answers through the router with Open WebUI's voice key, that key
//! reaches no chat and the chat key no audio route, and Open WebUI
//! reports the engine, model, voice and address `sesh up` set. It
//! prints no key, and nothing of what a model answered but its length.

use super::*;
use crate::host::http::FormFile;
use crate::webui::voice;

const ID: &str = "voice";

/// A quarter of a second of silence: 16 kHz, mono, 16-bit PCM in a WAV
/// file. Enough for a speech model to answer; what it answers isn't read.
fn silence() -> Vec<u8> {
    const RATE: u32 = 16_000;
    let data = vec![0u8; (RATE / 4 * 2) as usize];
    let mut out = Vec::with_capacity(44 + data.len());
    out.extend_from_slice(b"RIFF");
    out.extend_from_slice(&(36 + data.len() as u32).to_le_bytes());
    out.extend_from_slice(b"WAVEfmt ");
    out.extend_from_slice(&16u32.to_le_bytes());
    out.extend_from_slice(&1u16.to_le_bytes()); // PCM
    out.extend_from_slice(&1u16.to_le_bytes()); // one channel
    out.extend_from_slice(&RATE.to_le_bytes());
    out.extend_from_slice(&(RATE * 2).to_le_bytes()); // bytes a second
    out.extend_from_slice(&2u16.to_le_bytes()); // bytes a sample
    out.extend_from_slice(&16u16.to_le_bytes()); // bits a sample
    out.extend_from_slice(b"data");
    out.extend_from_slice(&(data.len() as u32).to_le_bytes());
    out.extend_from_slice(&data);
    out
}

/// A recording sent to `voice-in` with `key`.
fn transcribe(
    http: &dyn Http,
    router: &str,
    key: &str,
) -> anyhow::Result<crate::host::http::Reply> {
    let wav = silence();
    http.post_form(
        &format!(
            "{router}{}",
            sesh_core::voice_route(sesh_core::VOICE_IN).unwrap()
        ),
        Some(key),
        &[("model", sesh_core::VOICE_IN)],
        &FormFile {
            field: "file",
            name: "sesh-doctor.wav",
            content_type: "audio/wav",
            bytes: &wav,
        },
    )
}

/// A word sent to `voice-out` with `key`, in the install's voice.
fn speak(
    http: &dyn Http,
    router: &str,
    key: &str,
    name: &str,
) -> anyhow::Result<crate::host::http::Reply> {
    http.post(
        &format!(
            "{router}{}",
            sesh_core::voice_route(sesh_core::VOICE_OUT).unwrap()
        ),
        Some(key),
        &json!({"model": sesh_core::VOICE_OUT, "input": "sesh", "voice": name}),
    )
}

/// What went wrong with a call that should have been refused: nothing,
/// when the router answered with a refusal (any 4xx).
fn refused(what: &str, r: anyhow::Result<crate::host::http::Reply>) -> Option<String> {
    match r {
        Ok(r) if (400..500).contains(&r.status) => None,
        Ok(r) if r.status == 200 => Some(format!("{what} was answered, not refused")),
        Ok(r) => Some(format!(
            "{what}: the router answered {}, so it can't be told whether it is refused",
            r.status
        )),
        Err(e) => Some(format!("{what}: {e}")),
    }
}

pub(super) fn voice_check(
    config: &Config,
    secrets: &Secrets,
    http: &dyn Http,
    admin: &crate::webui::AdminSession,
) -> Check {
    let aliases = config.voice_aliases();
    if aliases.is_empty() {
        return Check::pass(
            ID,
            "voice is off: no voice-in or voice-out alias in sesh.toml",
        );
    }
    let Some(key) = secrets.get(secrets::VOICE_ROUTER_KEY) else {
        return Check::fail(ID, "no voice router key yet", "run `sesh up`");
    };
    let router = router_url(config);
    let mut problems = vec![];
    let voice_in = config.aliases.contains_key(sesh_core::VOICE_IN);
    if voice_in {
        match transcribe(http, &router, key) {
            Ok(r) if r.status == 200 && r.body.get("text").is_some_and(Value::is_string) => {}
            Ok(r) => problems.push(format!(
                "voice-in: the router answered {} to a recording, with no text",
                r.status
            )),
            Err(e) => problems.push(format!("voice-in: {e}")),
        }
    }
    if let Some(name) = config.voice_name() {
        match speak(http, &router, key, name) {
            Ok(r) if r.status == 200 && r.body.get("error").is_none() => {}
            Ok(r) => problems.push(format!(
                "voice-out: the router answered {} to text, with no audio",
                r.status
            )),
            Err(e) => problems.push(format!("voice-out: {e}")),
        }
    }
    // FR-006: each key reaches only its own side.
    let chat = json!({"model": crate::config::REQUIRED_ALIAS, "max_tokens": 1,
        "messages": [{"role": "user", "content": "ok"}]});
    problems.extend(refused(
        "a chat with the voice key",
        http.post(&format!("{router}/v1/chat/completions"), Some(key), &chat),
    ));
    match secrets.get(secrets::WEBUI_ROUTER_KEY) {
        Some(chat_key) => {
            if voice_in {
                problems.extend(refused(
                    "a recording with the chat key",
                    transcribe(http, &router, chat_key),
                ));
            }
            if let Some(name) = config.voice_name() {
                problems.extend(refused(
                    "speech with the chat key",
                    speak(http, &router, chat_key, name),
                ));
            }
        }
        None => problems.push("no router client key yet".into()),
    }
    // FR-009, FR-010: what the running Open WebUI uses.
    let base = crate::webui::base_url(config.ports.webui);
    match (
        secrets.get(secrets::WEBUI_ADMIN_EMAIL),
        secrets.get("WEBUI_ADMIN_PASSWORD"),
    ) {
        (Some(email), Some(pw)) => match admin
            .token(http, &base, email, pw)
            .map_err(|e| anyhow::anyhow!("{e}"))
            .and_then(|token| voice::reported(http, &base, &token))
        {
            Ok(reported) => problems.extend(voice::differences(config, &reported)),
            Err(e) => problems.push(format!("can't read Open WebUI's speech settings: {e}")),
        },
        _ => problems.push("no Open WebUI admin login in secrets.env".into()),
    }
    if problems.is_empty() {
        Check::pass(
            ID,
            format!(
                "{} through the router with a key of its own, which reaches no chat; the chat key reaches no audio route; Open WebUI uses the router for speech{}",
                aliases.join(" and "),
                match config.voice_name() {
                    Some(name) => format!(", in the voice {name}"),
                    None => String::new(),
                }
            ),
        )
    } else {
        Check::fail(
            ID,
            problems.join("; "),
            "run `sesh up`; check that the inference server serves the model each voice alias names on /v1/audio/transcriptions and /v1/audio/speech, and has the voice `[voice] name` names",
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::host::fake::FakeHttp;

    fn setup(voice_in: bool, voice_out: bool) -> (Config, Secrets) {
        let mut c = Config::new("http://srv/v1", "main");
        if voice_in {
            c.aliases.insert("voice-in".into(), "a-whisper".into());
        }
        if voice_out {
            c.aliases.insert("voice-out".into(), "a-kokoro".into());
            c.voice = Some(crate::config::Voice {
                name: "af_heart".into(),
            });
        }
        let mut s = Secrets::default();
        s.set("WEBUI_ROUTER_KEY", "sk-chat");
        s.set("VOICE_ROUTER_KEY", "sk-voice");
        s.set("WEBUI_ADMIN_EMAIL", "admin@sesh.local");
        s.set("WEBUI_ADMIN_PASSWORD", "pw");
        (c, s)
    }

    /// A router that keeps each key to its side, and an Open WebUI that
    /// reports what `sesh up` set. `leak` names one way it goes wrong.
    fn stack(leak: &'static str) -> FakeHttp {
        FakeHttp::keyed(move |_, url, bearer, body| {
            let voice = bearer == Some("sk-voice");
            if url.ends_with("/v1/audio/transcriptions") {
                let body = body.unwrap();
                assert_eq!(body["model"], "voice-in");
                assert_eq!(body["file"], "sesh-doctor.wav");
                assert_eq!(body["bytes"], 44 + 8000);
                if voice && leak == "no text" {
                    (200, json!({"words": []}))
                } else if voice || leak == "chat key transcribes" {
                    (200, json!({"text": ""}))
                } else {
                    (401, json!({"error": "key not allowed"}))
                }
            } else if url.ends_with("/v1/audio/speech") {
                let body = body.unwrap();
                assert_eq!(body["model"], "voice-out");
                assert_eq!(body["voice"], "af_heart");
                if voice && leak == "no voice" {
                    (500, json!({"error": "no such voice"}))
                } else if voice {
                    // Audio isn't JSON: the seam gives it as a string.
                    (200, json!(""))
                } else {
                    (403, json!({"error": "route not allowed"}))
                }
            } else if url.ends_with("/v1/chat/completions") {
                if voice && leak != "voice key chats" {
                    (403, json!({"error": "route not allowed"}))
                } else {
                    (200, json!({"choices": [{"message": {"content": "ok"}}]}))
                }
            } else if url.ends_with("/api/v1/auths/signin") {
                (200, json!({"token": "admin"}))
            } else if url.ends_with("/api/v1/audio/config") {
                let voice = if leak == "another voice" {
                    "alloy"
                } else {
                    "af_heart"
                };
                (
                    200,
                    json!({
                        "stt": {"ENGINE": "openai", "MODEL": "voice-in",
                            "OPENAI_API_BASE_URL": "http://litellm:4000/v1",
                            "OPENAI_API_KEY": "sk-voice"},
                        "tts": {"ENGINE": "openai", "MODEL": "voice-out", "VOICE": voice,
                            "OPENAI_API_BASE_URL": "http://litellm:4000/v1",
                            "OPENAI_API_KEY": "sk-voice",
                            "OPENAI_PARAMS": {"voice": "af_heart"}},
                    }),
                )
            } else {
                panic!("unexpected {url}")
            }
        })
    }

    fn run(c: &Config, s: &Secrets, http: &FakeHttp) -> Check {
        voice_check(c, s, http, &crate::webui::AdminSession::default())
    }

    #[test]
    fn with_no_voice_alias_it_passes_and_asks_nothing() {
        let (c, s) = setup(false, false);
        let http = FakeHttp::new(|_, url, _| panic!("asked {url}"));
        let check = run(&c, &s, &http);
        assert_eq!(check.status, Status::Pass);
        assert!(check.detail.starts_with("voice is off"), "{}", check.detail);
    }

    #[test]
    fn it_passes_when_each_key_keeps_to_its_side_and_prints_no_key() {
        let (c, s) = setup(true, true);
        let http = stack("");
        let check = run(&c, &s, &http);
        assert_eq!(check.status, Status::Pass, "{}", check.detail);
        assert!(check.detail.contains("voice-in and voice-out"));
        assert!(check.detail.contains("in the voice af_heart"));
        assert!(!check.detail.contains("sk-"), "{}", check.detail);
        // One alias: only its side is asked.
        let (c, s) = setup(true, false);
        let http = stack("");
        assert_eq!(run(&c, &s, &http).status, Status::Pass);
        assert!(
            !http
                .calls
                .borrow()
                .iter()
                .any(|c| c.ends_with("/v1/audio/speech"))
        );
    }

    #[test]
    fn each_way_it_goes_wrong_fails_by_name() {
        for (leak, says) in [
            (
                "no text",
                "voice-in: the router answered 200 to a recording, with no text",
            ),
            (
                "no voice",
                "voice-out: the router answered 500 to text, with no audio",
            ),
            (
                "voice key chats",
                "a chat with the voice key was answered, not refused",
            ),
            (
                "chat key transcribes",
                "a recording with the chat key was answered, not refused",
            ),
            (
                "another voice",
                "Open WebUI's text-to-speech voice is \"alloy\", not \"af_heart\"",
            ),
        ] {
            let (c, s) = setup(true, true);
            let check = run(&c, &s, &stack(leak));
            assert_eq!(check.status, Status::Fail, "{leak}");
            assert_eq!(check.detail, says, "{leak}");
            assert!(!check.detail.contains("sk-"));
        }
        // No key yet.
        let (c, mut s) = setup(true, true);
        s.remove("VOICE_ROUTER_KEY");
        let check = run(&c, &s, &FakeHttp::new(|_, url, _| panic!("asked {url}")));
        assert_eq!(check.detail, "no voice router key yet");
    }

    #[test]
    fn the_recording_is_a_wav_file_of_silence() {
        let wav = silence();
        assert_eq!(&wav[..4], b"RIFF");
        assert_eq!(&wav[8..16], b"WAVEfmt ");
        assert_eq!(wav.len(), 44 + 8000);
        assert!(wav[44..].iter().all(|b| *b == 0));
    }
}
