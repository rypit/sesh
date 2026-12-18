//! `webui-features` (specs/018 research.md R6, contracts/doctor.md): the
//! running Open WebUI has every pinned way out off, no tool server or
//! machine connection, no Tools, sesh's model entries without built-in
//! tools, skill sharing off, and the content-security policy `sesh up`
//! set, and the theme cards rely on (specs/035). It reads what Open WebUI
//! reports, through `webui.rs`, and fails on anything it can't read.

use super::*;
use crate::webui::{
    CHAT_KEY_SETTINGS, COLOUR_SCHEME_RULE, CUSTOM_CSS, KeySource, PINS, Source, THEME_VARS,
};

const ID: &str = "webui-features";

/// `models`: sesh's model entries (`agent-main` and each runtime).
pub(super) fn webui_check(
    config: &Config,
    secrets: &Secrets,
    http: &dyn Http,
    admin: &crate::webui::AdminSession,
    models: &[String],
) -> Check {
    let base = crate::webui::base_url(config.ports.webui);
    let (Some(email), Some(pw)) = (
        secrets.get(secrets::WEBUI_ADMIN_EMAIL),
        secrets.get("WEBUI_ADMIN_PASSWORD"),
    ) else {
        return Check::fail(
            ID,
            "no Open WebUI admin login in secrets.env",
            "run `sesh init`",
        );
    };
    let token = match admin.token(http, &base, email, pw) {
        Ok(t) => t,
        Err(e) => {
            return Check::fail(ID, e.to_string(), "check that Open WebUI is up (`sesh up`)");
        }
    };
    let policy = crate::webui::content_security_policy(&config.gateway.approvals_base_url);
    let problems = match crate::webui::features(http, &base, &token, models) {
        Ok(state) => problems(&state, &policy),
        Err(e) => vec![format!("can't read Open WebUI's settings: {e}")],
    };
    if problems.is_empty() {
        Check::pass(
            ID,
            format!(
                "{} settings pinned off, no tool servers, machines or Tools, built-in tools off on {} model entries and the router's alias hidden, the content-security policy set, the theme variables cards rely on and custom.css's colour-scheme rule in place",
                PINS.len(),
                models.len()
            ),
        )
    } else {
        Check::fail(
            ID,
            problems.join("; "),
            "restart Open WebUI to reset the pinned settings (they come from its environment); run `sesh up` for model entries and the policy; remove connections and Tools in Open WebUI's admin settings",
        )
    }
}

/// Each way the running Open WebUI differs from what sesh pins.
pub(super) fn problems(s: &crate::webui::Features, policy: &str) -> Vec<String> {
    let mut out = vec![];
    for p in PINS {
        let value = match p.source {
            Source::Feature(k) => s.config.pointer(&format!("/features/{k}")),
            Source::Permission(path) => s
                .permissions
                .pointer(&format!("/{}", path.replace('.', "/"))),
            Source::Connections(_, key) => s.connections.get(key),
            Source::Config(pointer) => s.config.pointer(pointer),
        };
        let off = match (p.value, value) {
            ("[]", Some(Value::Array(a))) => a.is_empty(),
            ("False", Some(Value::Bool(b))) => !b,
            (_, None) => {
                out.push(format!("can't read {} (an Open WebUI upgrade?)", p.env));
                continue;
            }
            _ => false,
        };
        if !off {
            out.push(format!(
                "{} is on (constitution {}: {})",
                p.env, p.principle, p.reason
            ));
        }
    }
    // specs/022: API keys are on, and limited to the chat routes.
    for k in CHAT_KEY_SETTINGS {
        let value = match k.source {
            KeySource::Feature(f) => s.config.pointer(&format!("/features/{f}")),
            KeySource::Permission(path) => s
                .permissions
                .pointer(&format!("/{}", path.replace('.', "/"))),
            KeySource::Admin(key) => s.admin.as_ref().and_then(|a| a.get(key)),
        };
        let ok = match (k.value, value) {
            (_, None) => {
                out.push(format!("can't read {} (an Open WebUI upgrade?)", k.env));
                continue;
            }
            ("True", Some(Value::Bool(b))) => *b,
            (want, Some(Value::String(got))) => got.trim() == want,
            _ => false,
        };
        if !ok {
            out.push(format!(
                "{} isn't {} (specs/022: {})",
                k.env, k.value, k.reason
            ));
        }
    }
    // specs/095: calls off and the engine controls hidden, always.
    out.extend(crate::webui::voice::always_problems(
        &s.config,
        &s.permissions,
    ));
    match &s.tools {
        Some(Value::Array(t)) if t.is_empty() => {}
        Some(Value::Array(t)) => out.push(format!(
            "{} Tools exist (constitution VI): {}",
            t.len(),
            t.iter()
                .filter_map(|x| x["id"].as_str())
                .collect::<Vec<_>>()
                .join(", ")
        )),
        _ => out.push("can't list Open WebUI's Tools".into()),
    }
    for (model, meta) in &s.models {
        match meta {
            None => out.push(format!("{model} has no model entry (run `sesh up`)")),
            Some(m) if !crate::webui::builtin_tools_off(m) => out.push(format!(
                "{model} has built-in tools on (constitution VI: a model could write skills or automations)"
            )),
            // specs/052 FR-003: the router's alias is no one's agent.
            Some(m) if model == crate::webui::PLAIN_MODEL && !crate::webui::is_hidden(m) => {
                out.push(format!(
                    "{model} is shown in the model list (it has no tools; run `sesh up` to hide it)"
                ))
            }
            Some(_) => {}
        }
    }
    match &s.policy {
        Some(p) if p == policy => {}
        Some(p) => out.push(format!(
            "Open WebUI's content-security policy is \"{p}\", not \"{policy}\""
        )),
        None => out.push(
            "Open WebUI sends no content-security policy (a reply could load outside images)"
                .into(),
        ),
    }
    // specs/031 FR-002: what a previewed page may do.
    match s.config.pointer("/ui/iframe_csp").and_then(Value::as_str) {
        Some(p) if p == crate::webui::IFRAME_POLICY => {}
        _ => out.push(
            "IFRAME_CSP isn't sesh's (a page previewed from a reply could send what it holds to another site)"
                .into(),
        ),
    }
    out.extend(theme_problems(&s.theme));
    out
}

/// specs/035 FR-011, FR-016: Open WebUI still uses every theme variable
/// the cards rely on, and serves the operator's `custom.css` with the
/// rule that gives the cards its light or dark setting.
fn theme_problems(t: &crate::webui::Theme) -> Vec<String> {
    let mut out = vec![];
    match &t.sheets {
        Some(css) => {
            let missing: Vec<&str> = THEME_VARS
                .iter()
                .copied()
                .filter(|v| !crate::webui::mentions(css, v))
                .collect();
            if !missing.is_empty() {
                out.push(format!(
                    "Open WebUI's stylesheets don't use {} (an upgrade renamed its theme variables; cards rely on them, webui/switches.txt)",
                    missing.join(", ")
                ));
            }
        }
        None => out.push("can't read Open WebUI's stylesheets (an Open WebUI upgrade?)".into()),
    }
    match &t.custom_css {
        Some(css) if crate::webui::holds_colour_scheme_rule(css) => {}
        Some(_) => out.push(format!(
            "Open WebUI's {CUSTOM_CSS} lacks the rule \"{COLOUR_SCHEME_RULE}\" (cards won't follow its light or dark setting; restore it in custom.css in the data directory)"
        )),
        None => out.push(format!(
            "Open WebUI doesn't serve {CUSTOM_CSS} (run `sesh up`)"
        )),
    }
    out
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::webui::Features;
    use serde_json::json;

    const POLICY: &str = "img-src 'self' data: blob:; media-src 'self' data: blob:; frame-src http://127.0.0.1:7002 blob:; connect-src 'self' data: blob:; form-action 'self'; object-src 'none'; style-src 'self' 'unsafe-inline'; font-src 'self' data:; base-uri 'self'; frame-ancestors 'self'";

    /// Sets the value at a JSON pointer, making each object on the way.
    fn set_at(root: &mut Value, pointer: &str, value: Value) {
        let mut at = root;
        for part in pointer.trim_start_matches('/').split('/') {
            at = &mut at[part];
        }
        *at = value;
    }

    /// What a correctly pinned Open WebUI reports.
    pub(crate) fn pinned() -> Features {
        let mut features = serde_json::Map::new();
        // specs/095: calls off for people.
        let mut permissions = json!({"workspace": {}, "sharing": {}, "chat": {"call": false}});
        let mut connections = serde_json::Map::new();
        // And the engine controls hidden.
        let mut config = json!({"ui": {"iframe_csp": crate::webui::IFRAME_POLICY, "visibility": {
            "settings.speech_to_text_engine": false,
            "settings.text_to_speech_engine": false,
        }}});
        for p in PINS {
            match p.source {
                Source::Config(pointer) => set_at(&mut config, pointer, json!(false)),
                Source::Feature(k) => {
                    features.insert(k.into(), json!(false));
                }
                Source::Permission(path) => {
                    let (a, b) = path.split_once('.').unwrap();
                    permissions[a][b] = json!(false);
                }
                Source::Connections(_, key) => {
                    connections.insert(key.into(), json!([]));
                }
            }
        }
        let mut admin = serde_json::Map::new();
        for k in CHAT_KEY_SETTINGS {
            let on = if k.value == "True" {
                json!(true)
            } else {
                json!(k.value)
            };
            match k.source {
                KeySource::Feature(f) => {
                    features.insert(f.into(), on);
                }
                KeySource::Permission(path) => {
                    let (a, b) = path.split_once('.').unwrap();
                    permissions[a][b] = on;
                }
                KeySource::Admin(key) => {
                    admin.insert(key.into(), on);
                }
            }
        }
        config["features"] = Value::Object(features);
        Features {
            admin: Some(Value::Object(admin)),
            config,
            permissions,
            connections: Value::Object(connections),
            tools: Some(json!([])),
            models: vec![
                ("agent-main".into(), Some(crate::webui::plain_entry_meta())),
                ("ana-bot".into(), Some(crate::webui::entry_meta())),
            ],
            policy: Some(POLICY.into()),
            theme: crate::webui::Theme {
                sheets: Some(crate::webui::tests::theme_sheet()),
                custom_css: Some(COLOUR_SCHEME_RULE.into()),
            },
        }
    }

    #[test]
    fn a_missing_theme_variable_or_colour_scheme_rule_fails_by_name() {
        // specs/035 FR-016: an upgrade that drops a variable.
        let mut s = pinned();
        s.theme.sheets = Some(
            crate::webui::tests::theme_sheet()
                .replace("--app-base-850,", "--app-base-855,")
                .replace("--app-fg,", "--app-foreground,"),
        );
        let got = problems(&s, POLICY);
        assert_eq!(got.len(), 1, "{got:?}");
        assert!(
            got[0].starts_with("Open WebUI's stylesheets don't use --app-base-850, --app-fg ("),
            "{got:?}"
        );
        let mut s = pinned();
        s.theme.sheets = None;
        assert_eq!(
            problems(&s, POLICY),
            vec!["can't read Open WebUI's stylesheets (an Open WebUI upgrade?)"]
        );
        // FR-011: the rule gone, commented out, or the file not served.
        for css in [
            "",
            "/* html.dark iframe{color-scheme:dark} html.light iframe{color-scheme:light} */",
            ":root{--app-bg:#123}",
        ] {
            let mut s = pinned();
            s.theme.custom_css = Some(css.into());
            let got = problems(&s, POLICY);
            assert_eq!(got.len(), 1, "{got:?}");
            assert!(got[0].contains("lacks the rule"), "{got:?}");
        }
        let mut s = pinned();
        s.theme.custom_css = None;
        assert_eq!(
            problems(&s, POLICY),
            vec!["Open WebUI doesn't serve /static/custom.css (run `sesh up`)"]
        );
    }

    #[test]
    fn a_pinned_open_webui_passes() {
        assert_eq!(problems(&pinned(), POLICY), Vec::<String>::new());
    }

    #[test]
    fn each_chat_key_setting_off_or_unreadable_fails_by_name() {
        // specs/022: above all the restriction, without which a chat key
        // reaches every route.
        for k in CHAT_KEY_SETTINGS {
            let mut s = pinned();
            let off = if k.value == "True" {
                json!(false)
            } else {
                json!("")
            };
            match k.source {
                KeySource::Feature(f) => s.config["features"][f] = off,
                KeySource::Permission(path) => {
                    let (a, b) = path.split_once('.').unwrap();
                    s.permissions[a][b] = off;
                }
                KeySource::Admin(key) => s.admin.as_mut().unwrap()[key] = off,
            }
            let got = problems(&s, POLICY);
            assert_eq!(got.len(), 1, "{}: {got:?}", k.env);
            assert!(
                got[0].starts_with(&format!("{} isn't {} (specs/022", k.env, k.value)),
                "{got:?}"
            );
        }
        // A wider allowance is a failure too.
        let mut s = pinned();
        s.admin.as_mut().unwrap()["API_KEYS_ALLOWED_ENDPOINTS"] =
            json!("/api/v1/chats,/api/v1/users");
        assert_eq!(problems(&s, POLICY).len(), 1);
        // The admin's settings can't be read: each setting there is named.
        let mut s = pinned();
        s.admin = None;
        let got = problems(&s, POLICY);
        assert_eq!(got.len(), 2, "{got:?}");
        assert!(got.iter().all(|g| g.starts_with("can't read ")));
    }

    #[test]
    fn each_pin_turned_on_fails_by_name() {
        for p in PINS {
            let mut s = pinned();
            match p.source {
                Source::Feature(k) => s.config["features"][k] = json!(true),
                Source::Permission(path) => {
                    let (a, b) = path.split_once('.').unwrap();
                    s.permissions[a][b] = json!(true);
                }
                Source::Connections(_, key) => {
                    s.connections[key] = json!([{"url": "http://files.example", "id": "files"}])
                }
                Source::Config(pointer) => set_at(&mut s.config, pointer, json!(true)),
            }
            let got = problems(&s, POLICY);
            assert_eq!(got.len(), 1, "{}: {got:?}", p.env);
            assert!(
                got[0].starts_with(&format!("{} is on (constitution {}", p.env, p.principle)),
                "{got:?}"
            );
        }
    }

    #[test]
    fn a_setting_it_cant_read_fails() {
        let mut s = pinned();
        s.config["features"]
            .as_object_mut()
            .unwrap()
            .remove("enable_channels");
        assert_eq!(
            problems(&s, POLICY),
            vec!["can't read ENABLE_CHANNELS (an Open WebUI upgrade?)"]
        );
        let mut s = pinned();
        s.tools = None;
        assert_eq!(problems(&s, POLICY), vec!["can't list Open WebUI's Tools"]);
    }

    #[test]
    fn the_plain_model_shown_in_the_list_fails() {
        // specs/052 FR-003: an entry someone un-hid in Open WebUI.
        let mut s = pinned();
        s.models[0].1 = Some(crate::webui::entry_meta());
        assert_eq!(
            problems(&s, POLICY),
            vec![
                "agent-main is shown in the model list (it has no tools; run `sesh up` to hide it)"
            ]
        );
    }

    #[test]
    fn tools_model_entries_and_the_policy_are_checked() {
        let mut s = pinned();
        s.tools = Some(json!([{"id": "fetch_url"}]));
        s.models[1].1 = Some(json!({"capabilities": {"builtin_tools": true}}));
        s.models.push(("ben-bot".into(), None));
        s.policy = None;
        let got = problems(&s, POLICY);
        assert_eq!(got.len(), 4, "{got:?}");
        assert!(got[0].contains("1 Tools exist") && got[0].contains("fetch_url"));
        assert!(got[1].starts_with("ana-bot has built-in tools on"));
        assert_eq!(got[2], "ben-bot has no model entry (run `sesh up`)");
        assert!(got[3].contains("no content-security policy"));
        let mut s = pinned();
        s.policy = Some("img-src *".into());
        assert!(problems(&s, POLICY)[0].contains("is \"img-src *\""));
        // specs/031 FR-002: a previewed page's own policy, missing or loosened.
        for odd in [json!(""), json!("default-src *"), Value::Null] {
            let mut s = pinned();
            s.config["ui"]["iframe_csp"] = odd;
            let got = problems(&s, POLICY);
            assert_eq!(got.len(), 1, "{got:?}");
            assert!(got[0].starts_with("IFRAME_CSP isn't sesh's"));
        }
    }

    /// A pinned Open WebUI's answers, for the doctor's other fakes.
    pub(crate) fn pinned_webui(method: &str, url: &str) -> Option<(u16, Value)> {
        let s = pinned();
        let path = url.split_once("://").map(|(_, r)| r).unwrap_or(url);
        let path = &path[path.find('/').unwrap_or(path.len())..];
        Some(match (method, path) {
            ("POST", "/api/v1/auths/signin") => (200, json!({"token": "t"})),
            ("GET", "/api/config") => (200, s.config),
            ("GET", "/api/v1/users/default/permissions") => (200, s.permissions),
            ("GET", "/api/v1/configs/tool_servers") => {
                (200, json!({"TOOL_SERVER_CONNECTIONS": []}))
            }
            ("GET", "/api/v1/configs/machines") => (200, json!({"MACHINE_CONNECTIONS": []})),
            ("GET", "/api/v1/tools/") => (200, json!([])),
            ("GET", crate::webui::ADMIN_CONFIG_PATH) => (200, s.admin.unwrap_or(Value::Null)),
            ("GET", p) if p.starts_with("/api/v1/models/model?id=agent-main") => {
                (200, json!({"meta": crate::webui::plain_entry_meta()}))
            }
            ("GET", p) if p.starts_with("/api/v1/models/model?id=") => {
                (200, json!({"meta": crate::webui::entry_meta()}))
            }
            ("GET", p) => (200, crate::webui::tests::themed(p)?),
            _ => return None,
        })
    }
}
