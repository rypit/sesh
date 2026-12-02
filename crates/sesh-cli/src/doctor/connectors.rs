//! Checks through the gateway: model aliases, the gateway itself, and
//! each connector's status from the admin API.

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
    match http.get(
        &format!("{}{path}", crate::credential::admin_url()),
        Some(token),
    ) {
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

/// Warns for each credential a connector needs that isn't set (specs/004 FR-012).
pub(super) fn credentials_check(secrets: &Secrets, http: &dyn Http) -> Check {
    let body = match admin_status("credentials", secrets, http, "/credentials") {
        Ok(b) => b,
        Err(c) => return c,
    };
    let missing: Vec<String> = body
        .as_array()
        .into_iter()
        .flatten()
        .filter(|c| c["state"] != "set")
        .map(|c| {
            format!(
                "{}/{} {}",
                c["connector"].as_str().unwrap_or("?"),
                c["name"].as_str().unwrap_or("?"),
                c["state"].as_str().unwrap_or("?")
            )
        })
        .collect();
    if missing.is_empty() {
        Check::pass("credentials", "every credential connectors need is set")
    } else {
        Check::warn(
            "credentials",
            format!("not set: {}", missing.join(", ")),
            "sesh credential request <connector> <NAME>",
        )
    }
}

/// specs/005 contracts/cli.md: each owner's Google connection. Missing is
/// fine (not everyone uses Google); revoked needs a new consent.
pub(super) fn google_check(secrets: &Secrets, http: &dyn Http) -> Check {
    let body = match admin_status("google", secrets, http, "/google/status") {
        Ok(b) => b,
        Err(c) => return c,
    };
    let all: Vec<(String, String)> = body
        .as_array()
        .into_iter()
        .flatten()
        .map(|c| {
            (
                c["owner"].as_str().unwrap_or("?").to_string(),
                c["state"].as_str().unwrap_or("?").to_string(),
            )
        })
        .collect();
    let with = |state: &str| -> Vec<&str> {
        all.iter()
            .filter(|(_, s)| s == state)
            .map(|(o, _)| o.as_str())
            .collect()
    };
    let (revoked, connected) = (with("revoked"), with("connected"));
    if !revoked.is_empty() {
        Check::warn(
            "google",
            format!("Google access was revoked for: {}", revoked.join(", ")),
            "sesh google connect <user>",
        )
    } else if connected.is_empty() {
        Check::pass("google", "no one has connected Google")
    } else {
        Check::pass("google", format!("connected: {}", connected.join(", ")))
    }
}

/// The gateway reaches Paperless (specs/005); not a safety component.
pub(super) fn paperless_check(secrets: &Secrets, http: &dyn Http) -> Check {
    match admin_status("paperless", secrets, http, "/paperless") {
        Ok(b) if b["state"] == "ok" => {
            Check::pass("paperless", "the gateway can reach the document service")
        }
        Ok(b) => Check::warn(
            "paperless",
            format!(
                "the document service: {}",
                b["message"].as_str().unwrap_or("unavailable")
            ),
            "check `docker compose logs paperless`, then `sesh up`",
        ),
        Err(c) => c,
    }
}

/// Schedules (specs/022 contracts/pages-and-cli.md): `schedules` warns
/// about ones paused because they can't run, results waiting to be
/// posted for more than an hour, and an unset time zone; `webui-chat-keys`
/// fails when Open WebUI refuses a person's chat key, since their
/// results then can't be posted.
pub(super) fn schedules_checks(secrets: &Secrets, http: &dyn Http) -> Vec<Check> {
    const ID: &str = "schedules";
    const KEYS: &str = "webui-chat-keys";
    let body = match admin_status(ID, secrets, http, "/schedules/status") {
        Ok(b) => b,
        Err(c) => return vec![c],
    };
    let live = body["live"].as_u64().unwrap_or(0);
    let mut problems = vec![];
    let paused = body["paused"].as_array().cloned().unwrap_or_default();
    if !paused.is_empty() {
        let which: Vec<String> = paused
            .iter()
            .map(|p| {
                format!(
                    "{} of {} ({})",
                    p["id"].as_str().unwrap_or("?"),
                    p["owner"].as_str().unwrap_or("?"),
                    p["why"].as_str().unwrap_or("?")
                )
            })
            .collect();
        problems.push(format!(
            "paused because they can't run: {}",
            which.join(", ")
        ));
    }
    let waiting = body["waiting_to_post"].as_u64().unwrap_or(0);
    if waiting > 0 && body["oldest_waiting_secs"].as_u64().unwrap_or(0) > 3600 {
        problems.push(format!(
            "{waiting} results have waited over an hour to be posted"
        ));
    }
    if live > 0 && body["time_zone"].is_null() {
        problems.push("no time zone is set, so times of day are in UTC".into());
    }
    let schedules = if problems.is_empty() {
        Check::pass(ID, format!("{live} schedules, none stuck"))
    } else {
        Check::warn(
            ID,
            problems.join("; "),
            "see `sesh schedule list <owner>`; resume with `sesh schedule resume`; set `[gateway] time_zone` in sesh.toml (an IANA name), then `sesh up`",
        )
    };
    let keys = body["chat_keys"].as_array().cloned().unwrap_or_default();
    let bad: Vec<String> = keys
        .iter()
        .filter(|k| matches!(k["state"].as_str(), Some("refused" | "missing")))
        .map(|k| {
            format!(
                "{} ({})",
                k["owner"].as_str().unwrap_or("?"),
                k["state"].as_str().unwrap_or("?")
            )
        })
        .collect();
    let unknown = keys.iter().any(|k| k["state"] == "unavailable");
    let chat_keys = if !bad.is_empty() {
        Check::fail(
            KEYS,
            format!(
                "Open WebUI doesn't accept the chat key of: {}; their schedules' results can't be posted",
                bad.join(", ")
            ),
            "run `sesh up`: it has Open WebUI issue a new key",
        )
    } else if unknown {
        Check::warn(
            KEYS,
            "Open WebUI couldn't be asked about the chat keys",
            "check that Open WebUI is up (`sesh up`)",
        )
    } else {
        Check::pass(
            KEYS,
            format!("{} chat keys accepted by Open WebUI", keys.len()),
        )
    };
    vec![schedules, chat_keys]
}

/// Long tasks (specs/023 contracts/pages-and-cli.md): warns about tasks
/// still in progress past their deadline, and results that have waited
/// over an hour to be posted.
pub(super) fn tasks_check(secrets: &Secrets, http: &dyn Http) -> Check {
    const ID: &str = "tasks";
    let body = match admin_status(ID, secrets, http, "/tasks/status") {
        Ok(b) => b,
        Err(c) => return c,
    };
    let mut problems = vec![];
    let overdue = body["overdue"].as_array().cloned().unwrap_or_default();
    if !overdue.is_empty() {
        let which: Vec<String> = overdue
            .iter()
            .map(|t| {
                format!(
                    "{} of {} ({})",
                    t["id"].as_str().unwrap_or("?"),
                    t["owner"].as_str().unwrap_or("?"),
                    t["state"].as_str().unwrap_or("?")
                )
            })
            .collect();
        problems.push(format!(
            "in progress past their deadline: {}",
            which.join(", ")
        ));
    }
    let waiting = body["waiting_to_post"].as_u64().unwrap_or(0);
    if waiting > 0 && body["oldest_waiting_secs"].as_u64().unwrap_or(0) > 3600 {
        problems.push(format!(
            "{waiting} results have waited over an hour to be posted"
        ));
    }
    if problems.is_empty() {
        Check::pass(
            ID,
            format!(
                "{} tasks in progress, none stuck",
                body["live"].as_u64().unwrap_or(0)
            ),
        )
    } else {
        Check::warn(
            ID,
            problems.join("; "),
            "see `sesh task list <owner>`; cancel one with `sesh task cancel`; check that Open WebUI is up and the chat keys are accepted (`webui-chat-keys`)",
        )
    }
}

/// Memory (specs/011, specs/027): the store answers. Facts are found by
/// their words at once and by meaning once embedded; the `search` check
/// says which models serve that.
pub(super) fn memory_check(secrets: &Secrets, http: &dyn Http) -> Check {
    let body = match admin_status("memory", secrets, http, "/memory/status") {
        Ok(b) => b,
        Err(c) => return c,
    };
    if body["state"] != "ok" {
        return Check::warn(
            "memory",
            "the memory store is unavailable",
            "check `docker compose logs gateway postgres`, then `sesh up`",
        );
    }
    let missing = body["missing"].as_u64().unwrap_or(0);
    if body["embed"] != true {
        return Check::warn(
            "memory",
            "no embedding model is set; recall matches words only",
            "name one as sesh-embed under [aliases] in sesh.toml, with its vector size as dimensions under [gateway.search], then `sesh up`",
        );
    }
    if missing > 0 {
        return Check::warn(
            "memory",
            format!("{missing} facts wait for their vector"),
            "they are filled in within a minute; if not, see the `search` and `model-channel` checks",
        );
    }
    Check::pass("memory", "facts are found by words and by meaning")
}

/// Files (specs/028): the entries answer, nothing has waited over an
/// hour to be read, and what the age limit is.
pub(super) fn files_check(secrets: &Secrets, http: &dyn Http) -> Check {
    const ID: &str = "files";
    let b = match admin_status(ID, secrets, http, "/files/status") {
        Ok(b) => b,
        Err(c) => return c,
    };
    if b["state"] != "ok" {
        return Check::fail(
            ID,
            "the file index is unavailable",
            "check `docker compose logs gateway postgres`, then `sesh up`",
        );
    }
    let people = b["people"].as_array().cloned().unwrap_or_default();
    let files: u64 = people
        .iter()
        .map(|p| p["files"].as_u64().unwrap_or(0))
        .sum();
    let stuck: Vec<String> = people
        .iter()
        .filter(|p| p["oldest_waiting_secs"].as_u64().unwrap_or(0) > 3600)
        .map(|p| {
            format!(
                "{} of {}'s",
                p["waiting"].as_u64().unwrap_or(0),
                p["owner"].as_str().unwrap_or("?")
            )
        })
        .collect();
    if !stuck.is_empty() {
        return Check::warn(
            ID,
            format!(
                "files have waited over an hour to be read: {}",
                stuck.join(", ")
            ),
            "check that Open WebUI is up and the chat keys are accepted (`webui-chat-keys`), and that the models answer (`model-channel`)",
        );
    }
    let age = match b["max_age_days"].as_u64().unwrap_or(0) {
        0 => "none is removed for its age".to_string(),
        d => format!(
            "removed after {d} days ({} since the gateway started)",
            b["removed_by_age"].as_u64().unwrap_or(0)
        ),
    };
    Check::pass(
        ID,
        format!("{files} files of {} people; {age}", people.len()),
    )
}

/// Search (specs/027): the index answers, the vector column is the size
/// the settings say, and the two models are set; or what is missing and
/// what that costs.
pub(super) fn search_check(secrets: &Secrets, http: &dyn Http) -> Check {
    const ID: &str = "search";
    let b = match admin_status(ID, secrets, http, "/search/status") {
        Ok(b) => b,
        Err(c) => return c,
    };
    if b["state"] != "ok" {
        return Check::fail(
            ID,
            "the index is unavailable",
            "check `docker compose logs gateway postgres`, then `sesh up`",
        );
    }
    let counts = b["counts"].as_array().cloned().unwrap_or_default();
    let sum = |k: &str| {
        counts
            .iter()
            .map(|c| c[k].as_u64().unwrap_or(0))
            .sum::<u64>()
    };
    let (passages, waiting) = (sum("passages"), sum("waiting"));
    let dims = b["embed"]["dimensions"].as_u64();
    let embeds = b["embed"]["configured"] == true && dims.is_some();
    if embeds && b["column"].as_u64() != dims {
        return Check::fail(
            ID,
            format!(
                "the index's vectors aren't the size [gateway.search] dimensions says ({})",
                dims.unwrap_or(0)
            ),
            "run `sesh up`: it resizes the column, and passages are embedded again",
        );
    }
    let mut missing = vec![];
    if !embeds {
        missing.push("no embedding model (search matches phrases and words, not meaning)");
    }
    if b["rerank"]["configured"] != true {
        missing.push("no reranking model (results come in the combined order)");
    }
    if !missing.is_empty() {
        return Check::warn(
            ID,
            missing.join("; "),
            "name them as sesh-embed and sesh-rerank under [aliases] in sesh.toml, with the embedding model's vector size as dimensions under [gateway.search], then `sesh up`",
        );
    }
    if waiting > 0 {
        return Check::warn(
            ID,
            format!(
                "{waiting} of {passages} passages wait for a vector; they are found by phrases and words meanwhile"
            ),
            "they are embedded in the background; if the number doesn't fall, see the `model-channel` check",
        );
    }
    Check::pass(
        ID,
        format!("{passages} passages indexed, matched by phrase, words and meaning, and reranked"),
    )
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

/// specs/006 contracts/cli.md: feeds per owner, from Miniflux through the
/// gateway; warns when Miniflux is unreachable or a feed's last update
/// failed (Miniflux is not a safety component, like Paperless).
pub(super) fn feeds_check(secrets: &Secrets, http: &dyn Http) -> Check {
    let body = match admin_status("feeds", secrets, http, "/feeds") {
        Ok(b) => b,
        Err(c) => return c,
    };
    if body["state"] != "ok" {
        return Check::warn(
            "feeds",
            format!(
                "the feed service: {}",
                body["message"].as_str().unwrap_or("unavailable")
            ),
            "check `docker compose logs miniflux`, then `sesh up`",
        );
    }
    let feeds: Vec<&Value> = body["feeds"].as_array().into_iter().flatten().collect();
    let mut per_owner: std::collections::BTreeMap<&str, usize> = Default::default();
    for f in &feeds {
        *per_owner
            .entry(f["owner"].as_str().unwrap_or("?"))
            .or_default() += 1;
    }
    let failed: Vec<String> = feeds
        .iter()
        .filter_map(|f| {
            f["error"].as_str().map(|e| {
                format!(
                    "{}/{} ({e})",
                    f["owner"].as_str().unwrap_or("?"),
                    f["name"].as_str().unwrap_or("?")
                )
            })
        })
        .collect();
    if !failed.is_empty() {
        return Check::warn(
            "feeds",
            format!("last update failed: {}", failed.join(", ")),
            "check the address, or `sesh feed remove <owner> <name>`",
        );
    }
    if per_owner.is_empty() {
        return Check::pass("feeds", "no feeds yet");
    }
    let counts: Vec<String> = per_owner.iter().map(|(o, n)| format!("{o} {n}")).collect();
    Check::pass("feeds", format!("feeds: {}", counts.join(", ")))
}
