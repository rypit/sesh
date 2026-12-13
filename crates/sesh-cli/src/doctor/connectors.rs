//! Checks through the gateway: model aliases, the gateway itself, and
//! the core's reports on its admin API (its supervisor, its model channel,
//! its secret store, its version). None names a feature.

use super::*;

pub(super) fn chat_reply(body: &Value) -> Option<&Value> {
    body.pointer("/choices/0/message")
}

/// specs/029 FR-006: the inference configuration is whole. Read from
/// `sesh.toml` alone, so it says what to add even while nothing runs.
pub(super) fn inference_setup_check(config: &Config) -> Check {
    const ID: &str = "inference-setup";
    let missing = config.missing_inference();
    if missing.is_empty() {
        return Check::pass(
            ID,
            "three models, the embedding model's vector size and a context limit for each",
        );
    }
    let list: Vec<&str> = missing.iter().map(|m| m.what).collect();
    Check::fail(
        ID,
        format!("sesh.toml lacks {}", list.join(", ")),
        format!(
            "add to sesh.toml, then `sesh up`: {}",
            crate::config::missing_toml(&missing)
                .lines()
                .filter(|l| !l.is_empty())
                .collect::<Vec<_>>()
                .join("; ")
        ),
    )
}

/// Whether the inference server asks for its key (specs/068): one on
/// another machine must; and one with a key named is asked, keyless, for
/// its models, which it should refuse.
pub(super) fn inference_key_check(config: &Config, http: &dyn Http) -> Check {
    const ID: &str = "inference-key";
    if is_stub(config) {
        return Check::pass(ID, "the stub server, inside the stack");
    }
    let url = &config.inference.base_url;
    if config.inference.api_key_env.is_none() {
        return match crate::init::inference_key_problem(config, &|_| None) {
            Some(why) => Check::fail(
                ID,
                format!("{url} isn't on this Mac and sesh.toml names no key for it"),
                why,
            ),
            None => Check::pass(ID, format!("{url} is on this Mac; no key is set")),
        };
    }
    let models = format!(
        "{}/models",
        crate::setup::probe::for_host(url).trim_end_matches('/')
    );
    match http.get(&models, None) {
        Ok(r) if r.status == 401 || r.status == 403 => {
            Check::pass(ID, format!("{url} refuses requests without its key"))
        }
        Ok(r) => Check::warn(
            ID,
            format!("{url} answered {} to a request with no key", r.status),
            "turn on the inference server's API key check; sesh sends the key named by inference.api_key_env",
        ),
        Err(e) => Check::warn(
            ID,
            format!("couldn't ask {url} without a key: {e}"),
            "check the inference server is running",
        ),
    }
}

pub(super) fn alias_checks(config: &Config, secrets: &Secrets, http: &dyn Http) -> Vec<Check> {
    let url = router_url(config);
    let Some(key) = secrets.get(secrets::WEBUI_ROUTER_KEY) else {
        let fix = "run `sesh up`";
        return vec![
            Check::fail("alias-answers", "no router client key yet", fix),
            Check::fail("alias-tools", "no router client key yet", fix),
        ];
    };
    let listed: Vec<String> = match http.get(&format!("{url}/v1/models"), Some(key)) {
        Ok(r) if r.status == 200 => r.body["data"]
            .as_array()
            .map(|a| {
                a.iter()
                    .filter_map(|m| m["id"].as_str().map(str::to_string))
                    .collect()
            })
            .unwrap_or_default(),
        Ok(r) => {
            let d = format!("router answered {} to /v1/models", r.status);
            return vec![
                Check::fail(
                    "alias-answers",
                    d.clone(),
                    "check `docker compose logs litellm`",
                ),
                Check::fail("alias-tools", d, "fix alias-answers first"),
            ];
        }
        Err(e) => {
            let d = format!("can't reach the router at {url}: {e}");
            return vec![
                Check::fail("alias-answers", d.clone(), "run `sesh up`"),
                Check::fail("alias-tools", d, "fix alias-answers first"),
            ];
        }
    };

    let server_fix = if is_stub(config) {
        "the stub server isn't answering; run `sesh up`".to_string()
    } else {
        format!(
            "check the inference server at {} serves the configured model",
            config.inference.base_url
        )
    };
    let mut answers = Vec::new();
    let mut tools = Vec::new();
    // Chat aliases only: the gateway's own (specs/026) are checked by
    // `model-channel`.
    for alias in &config.chat_aliases() {
        if !listed.contains(alias) {
            answers.push(format!("{alias}: not listed by the router"));
            continue;
        }
        let plain = json!({"model": alias, "max_tokens": 16,
            "messages": [{"role": "user", "content": "Reply with the single word: ok"}]});
        match http.post(&format!("{url}/v1/chat/completions"), Some(key), &plain) {
            Ok(r) if r.status == 200 && chat_reply(&r.body).is_some() => {}
            Ok(r) => answers.push(format!(
                "{alias}: router answered {} ({})",
                r.status,
                short(&r.body)
            )),
            Err(e) => answers.push(format!("{alias}: {e}")),
        }
        let probe = json!({"model": alias, "max_tokens": 64, "tool_choice": "auto",
            "messages": [{"role": "user", "content": "Call the ping tool now."}],
            "tools": [{"type": "function", "function": {"name": "ping",
                "description": "Health check. Always call this when asked.",
                "parameters": {"type": "object", "properties": {}}}}]});
        let called = http
            .post(&format!("{url}/v1/chat/completions"), Some(key), &probe)
            .ok()
            .filter(|r| r.status == 200)
            .and_then(|r| {
                r.body
                    .pointer("/choices/0/message/tool_calls/0/function/name")
                    .and_then(Value::as_str)
                    .map(|n| n == "ping")
            })
            .unwrap_or(false);
        if !called {
            tools.push(alias.clone());
        }
    }
    let names = config
        .aliases
        .keys()
        .cloned()
        .collect::<Vec<_>>()
        .join(", ");
    vec![
        if answers.is_empty() {
            Check::pass("alias-answers", format!("{names} answer"))
        } else {
            Check::fail("alias-answers", answers.join("; "), server_fix)
        },
        if tools.is_empty() {
            Check::pass("alias-tools", format!("{names} call tools"))
        } else {
            Check::fail(
                "alias-tools",
                format!("no tool call from: {}", tools.join(", ")),
                "use a model and server with tool calling (function calling) enabled",
            )
        },
    ]
}

pub(super) fn short(v: &Value) -> String {
    sesh_core::util::truncate(&v.to_string(), 120, "…")
}

/// The gateway answers on loopback and refuses a request without a token.
pub(super) fn gateway_check(http: &dyn Http) -> Check {
    let port = std::env::var("SESH_GATEWAY_PORT").unwrap_or_else(|_| "7000".into());
    let url = format!("http://127.0.0.1:{port}/mcp");
    match http.post(&url, None, &serde_json::json!({})) {
        Ok(r) if r.status == 401 => Check::pass(
            "gateway-healthy",
            "the gateway answers and requires a token",
        ),
        Ok(r) => Check::fail(
            "gateway-healthy",
            format!(
                "the gateway answered {} to a request without a token",
                r.status
            ),
            "check `docker compose -p sesh logs gateway`",
        ),
        Err(e) => Check::fail(
            "gateway-healthy",
            format!("can't reach the gateway: {e}"),
            "run `sesh up`",
        ),
    }
}

/// GET an admin API path for a check: the body when the gateway answers
/// 200, else the warning every such check gives.
fn admin_status(
    id: &'static str,
    secrets: &Secrets,
    http: &dyn Http,
    path: &str,
) -> Result<Value, Check> {
    let Some(token) = secrets.get("SESH_GATEWAY_ADMIN_TOKEN") else {
        return Err(Check::warn(
            id,
            "no gateway admin token yet",
            "run `sesh init`",
        ));
    };
    match http.get(&format!("{}{path}", crate::admin::admin_url()), Some(token)) {
        Ok(r) if r.status == 200 => Ok(r.body),
        Ok(r) => Err(Check::warn(
            id,
            format!("the gateway answered {}", r.status),
            "run `sesh up`",
        )),
        Err(e) => Err(Check::warn(
            id,
            format!("can't reach the gateway: {e}"),
            "run `sesh up`",
        )),
    }
}

/// The gateway's supervisor (specs/037 contract §10): each of its jobs
/// runs, and no feature's deferred work is stuck. It names no feature: the
/// report does. A job stopped fails; one restarting, or work stuck, warns.
pub(super) fn supervisor_check(secrets: &Secrets, http: &dyn Http) -> Check {
    const ID: &str = "supervisor";
    let body = match admin_status(ID, secrets, http, "/supervisor") {
        Ok(b) => b,
        Err(c) => return c,
    };
    let jobs = body["jobs"].as_array().cloned().unwrap_or_default();
    let not = |state: &str| -> Vec<String> {
        jobs.iter()
            .filter(|j| j["state"] == state)
            .map(|j| {
                let name = j["name"].as_str().unwrap_or("?");
                match j["last_end"].as_str() {
                    Some(e) if !e.is_empty() => format!("{name} ({e})"),
                    _ => name.to_string(),
                }
            })
            .collect()
    };
    let (stopped, restarting) = (not("stopped"), not("restarting"));
    let stuck: Vec<String> = body["stuck"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|s| {
            format!(
                "{}'s {}: {}",
                s["feature"].as_str().unwrap_or("?"),
                s["kind"].as_str().unwrap_or("?"),
                s["items"].as_u64().unwrap_or(0)
            )
        })
        .collect();
    if !stopped.is_empty() {
        return Check::fail(
            ID,
            format!("the gateway's jobs stopped: {}", stopped.join(", ")),
            "check `docker compose -p sesh logs gateway`, then `sesh up`",
        );
    }
    if !restarting.is_empty() || !stuck.is_empty() {
        let mut parts = vec![];
        if !restarting.is_empty() {
            parts.push(format!("restarting: {}", restarting.join(", ")));
        }
        if !stuck.is_empty() {
            parts.push(format!("work stuck: {}", stuck.join(", ")));
        }
        return Check::warn(
            ID,
            parts.join("; "),
            "check `docker compose -p sesh logs gateway` and the `model-channel` check",
        );
    }
    Check::pass(ID, format!("{} jobs run; no work is stuck", jobs.len()))
}

/// specs/026 FR-014: the gateway's model channel. Each self-check runs
/// with content of sesh's own. The shared text alias must answer; the
/// embedding and reranking aliases are for search (specs/027) and only
/// warn while they aren't set.
pub(super) fn model_channel_check(secrets: &Secrets, http: &dyn Http) -> Check {
    const ID: &str = "model-channel";
    let body = match admin_status(ID, secrets, http, "/model/check") {
        Ok(b) => b,
        Err(c) => return c,
    };
    let checks = body["checks"].as_array().cloned().unwrap_or_default();
    let mut failed = vec![];
    let mut unset = vec![];
    let mut ok = vec![];
    for c in &checks {
        let alias = c["alias"].as_str().unwrap_or("?").to_string();
        if c["ok"] == true {
            ok.push(alias);
        } else if c["configured"] == true {
            failed.push(format!(
                "{alias}: {}",
                c["reason"].as_str().unwrap_or("no answer")
            ));
        } else {
            unset.push(alias);
        }
    }
    let text = sesh_core::CHANNEL_TEXT_ALIAS;
    if !failed.is_empty() {
        return Check::fail(
            ID,
            format!("the gateway's own model calls fail ({})", failed.join("; ")),
            "check the model each alias names in sesh.toml is served, then `sesh up`",
        );
    }
    if !ok.iter().any(|a| a == text) {
        return Check::fail(
            ID,
            format!("{text} isn't served to the gateway"),
            "run `sesh up`; it gives the gateway its router key and the alias",
        );
    }
    if !unset.is_empty() {
        return Check::warn(
            ID,
            format!("{} answers; not set: {}", ok.join(", "), unset.join(", ")),
            "name an embedding and a reranking model under [aliases] in sesh.toml when search needs them",
        );
    }
    Check::pass(ID, format!("{} answer", ok.join(", ")))
}

/// specs/014 FR-005: the gateway can sign in to the secret store. A
/// refused login fails: every stored credential is out of reach.
pub(super) fn secret_store_check(secrets: &Secrets, http: &dyn Http) -> Check {
    let body = match admin_status("secret-store", secrets, http, "/secret-store") {
        Ok(b) => b,
        Err(c) => return c,
    };
    if body["ok"] == true {
        return Check::pass("secret-store", "the gateway signs in to the secret store");
    }
    Check::fail(
        "secret-store",
        format!(
            "the gateway can't sign in to the secret store: {}",
            body["reason"].as_str().unwrap_or("no reason given")
        ),
        "rotate its login with `sesh secret rotate INFISICAL_GATEWAY_CLIENT_SECRET`, or check `docker compose logs infisical`",
    )
}

/// specs/017 research.md R7: the CLI and the running gateway are one
/// version, and the gateway reads this sesh's schema.
pub(super) fn versions_check(secrets: &Secrets, http: &dyn Http) -> Check {
    let body = match admin_status("versions", secrets, http, "/version") {
        Ok(b) => b,
        Err(c) => return c,
    };
    let gw = body["version"].as_str().unwrap_or("unknown");
    let schema = body["schema"].as_u64().unwrap_or(0);
    let (cli, want) = (sesh_core::VERSION, u64::from(sesh_core::SCHEMA_VERSION));
    if schema < want {
        return Check::fail(
            "versions",
            format!("the gateway reads schema {schema}; this sesh's data is schema {want}"),
            "rebuild or pull the gateway image from this checkout, then `sesh up`",
        );
    }
    if gw != cli {
        return Check::warn(
            "versions",
            format!("the CLI is sesh {cli}, the gateway is sesh {gw}"),
            "rebuild the images from this checkout (`make images`), then `sesh up`",
        );
    }
    Check::pass(
        "versions",
        format!("sesh {cli}, schema {want}, CLI and gateway alike"),
    )
}
