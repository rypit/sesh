//! `sesh <feature> <action> <owner> [--arg value]...`: the one generic
//! client for every feature's commands (specs/037 contract §11, ADR 0043
//! d3). It asks the gateway's admin API which commands there are, with
//! their arguments and help, checks the arguments against what the action
//! declares, runs it for the owner named, and prints the result in the
//! form the action declares. It holds no name, route or code of any one
//! feature: the gateway is the only list.

use crate::admin::{admin_get, admin_post};
use crate::host::http::Http;
use anyhow::{Result, bail};
use serde_json::{Map, Value, json};
use std::path::Path;

/// How to call it, said when the words don't.
const USAGE: &str = "usage: sesh <feature> <action> <owner> [--argument value]...";

/// Runs the command the words name; the lines to print.
pub fn run(dir: &Path, http: &dyn Http, words: &[String]) -> Result<Vec<String>> {
    let Some(feature) = words.first() else {
        bail!("{USAGE}");
    };
    let r = admin_get(dir, http, "/commands")?;
    match r.status {
        200 => {}
        401 | 403 => bail!("the gateway refused the admin token; run `sesh up`"),
        s => bail!("the gateway answered {s}"),
    }
    let features = r.body["features"].as_array().cloned().unwrap_or_default();
    let Some(f) = features.iter().find(|f| f["id"] == feature.as_str()) else {
        let names: Vec<&str> = features.iter().filter_map(|f| f["id"].as_str()).collect();
        bail!(
            "no feature named {feature} has commands; the gateway's are: {}",
            if names.is_empty() {
                "none".to_string()
            } else {
                names.join(", ")
            }
        );
    };
    let actions = f["actions"].as_array().cloned().unwrap_or_default();
    let help = || -> Vec<String> {
        let mut out = vec![
            format!("{feature}: {}", f["about"].as_str().unwrap_or("")),
            USAGE.to_string(),
        ];
        for a in &actions {
            out.push(format!(
                "  {:<12} {}",
                a["id"].as_str().unwrap_or("?"),
                a["about"].as_str().unwrap_or("")
            ));
        }
        out
    };
    let Some(action) = words.get(1).filter(|w| !w.starts_with('-')) else {
        return Ok(help());
    };
    let Some(a) = actions.iter().find(|a| a["id"] == action.as_str()) else {
        bail!("{feature} has no command {action}; see `sesh {feature}`");
    };
    let rest = &words[2..];
    if rest.iter().any(|w| w == "--help" || w == "-h") {
        return Ok(action_help(feature, a));
    }
    let (owner, args) = parse(&a["input"], rest)
        .map_err(|e| anyhow::anyhow!("{e}; see `sesh {feature} {action} --help`"))?;
    let r = admin_post(
        dir,
        http,
        &format!("/commands/{feature}/{action}"),
        &json!({"owner": owner, "args": args}),
    )?;
    let said = r.body["message"].as_str().unwrap_or("").to_string();
    match r.status {
        200 => {}
        404 if said == "no such user" => bail!("no user named {owner}; see `sesh user list`"),
        401 | 403 => bail!("the gateway refused the admin token; run `sesh up`"),
        s if said.is_empty() => bail!("the gateway answered {s}"),
        _ => bail!("{said}"),
    }
    let mut out = print(&r.body["result"], a["print"].as_str().unwrap_or("json"));
    // An action that asks the person for something (a login) gives the
    // operator the card's address to hand them: its secret is in its
    // fragment, so it goes to that person only.
    let cards: Vec<&str> = r.body["cards"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .collect();
    if !cards.is_empty() {
        out.push(format!(
            "Hand this link to {owner} only; what they type there goes to the secret store, never here:"
        ));
        out.extend(cards.iter().map(|c| c.to_string()));
    }
    Ok(out)
}

/// `sesh card <feature> <card> <owner> [--about <id>]`: a link that opens
/// one card of one feature as the person's own page, for the owner named,
/// as the gateway issues it (its grant bound to that owner and that card).
/// The link holds its secret in its fragment: whoever has the link can
/// open the card until it expires, so it is printed for the operator to
/// hand to that person only. Generic: it names no feature or card.
pub fn card(
    dir: &Path,
    http: &dyn Http,
    feature: &str,
    card: &str,
    owner: &str,
    about: Option<&str>,
) -> Result<Vec<String>> {
    let mut body = json!({"owner": owner});
    if let Some(a) = about {
        body["about"] = json!(a);
    }
    let r = admin_post(dir, http, &format!("/cards/{feature}/{card}"), &body)?;
    let said = r.body["message"].as_str().unwrap_or("").to_string();
    match r.status {
        200 => {}
        404 if said == "no such user" => bail!("no user named {owner}; see `sesh user list`"),
        404 => bail!("{feature} has no card named {card}"),
        401 | 403 => bail!("the gateway refused the admin token; run `sesh up`"),
        s if said.is_empty() => bail!("the gateway answered {s}"),
        _ => bail!("{said}"),
    }
    let Some(address) = r.body["address"].as_str() else {
        bail!("no link in the gateway's reply");
    };
    let mut out = vec![
        format!("Give this link to {owner} only: it opens their {feature} {card} card."),
        address.to_string(),
    ];
    // What the page does, when the gateway says (a connect page): one
    // printable line of its own words, or nothing.
    if let Some(says) = r.body["says"]
        .as_str()
        .filter(|s| !s.is_empty() && s.len() <= 400 && s.chars().all(|c| !c.is_control()))
    {
        out.push(says.to_string());
    }
    Ok(out)
}

/// One command's arguments, from its declared input.
fn action_help(feature: &str, a: &Value) -> Vec<String> {
    let id = a["id"].as_str().unwrap_or("?");
    let mut out = vec![
        format!("{feature} {id}: {}", a["about"].as_str().unwrap_or("")),
        format!("usage: sesh {feature} {id} <owner> [--argument value]..."),
    ];
    let required: Vec<&str> = a["input"]["required"]
        .as_array()
        .map(|r| r.iter().filter_map(Value::as_str).collect())
        .unwrap_or_default();
    if let Some(props) = a["input"]["properties"].as_object() {
        for (name, p) in props {
            let kind = match p.get("enum").and_then(Value::as_array) {
                Some(e) => e
                    .iter()
                    .filter_map(Value::as_str)
                    .collect::<Vec<_>>()
                    .join("|"),
                None => p["type"].as_str().unwrap_or("string").to_string(),
            };
            let need = if required.contains(&name.as_str()) {
                " (required)"
            } else {
                ""
            };
            out.push(format!("  --{:<14} {kind}{need}", name.replace('_', "-")));
        }
    }
    out
}

/// The owner and the arguments `words` give, checked against `input`: no
/// argument it doesn't declare, each of its type, every required one.
fn parse(input: &Value, words: &[String]) -> Result<(String, Value), String> {
    let props = input["properties"].as_object().cloned().unwrap_or_default();
    let mut owner = None;
    let mut args = Map::new();
    let mut i = 0;
    while i < words.len() {
        let w = &words[i];
        i += 1;
        let Some(flag) = w.strip_prefix("--") else {
            if owner.is_some() {
                return Err(format!("{w:?} is one word too many"));
            }
            owner = Some(w.clone());
            continue;
        };
        let (name, inline) = match flag.split_once('=') {
            Some((n, v)) => (n.replace('-', "_"), Some(v.to_string())),
            None => (flag.replace('-', "_"), None),
        };
        let Some(p) = props.get(&name) else {
            let known: Vec<String> = props
                .keys()
                .map(|k| format!("--{}", k.replace('_', "-")))
                .collect();
            return Err(format!(
                "no argument --{flag}; this command takes {}",
                if known.is_empty() {
                    "none".into()
                } else {
                    known.join(", ")
                }
            ));
        };
        let kind = p["type"].as_str().unwrap_or("string");
        let raw = match (inline, kind) {
            (Some(v), _) => v,
            // A flag alone is true.
            (None, "boolean") if words.get(i).is_none_or(|n| n != "true" && n != "false") => {
                "true".to_string()
            }
            (None, _) => {
                let Some(v) = words.get(i) else {
                    return Err(format!("--{flag} needs a value"));
                };
                i += 1;
                v.clone()
            }
        };
        let item = if kind == "array" { &p["items"] } else { p };
        let v = value(item, &raw).map_err(|e| format!("--{flag}: {e}"))?;
        if kind == "array" {
            let list = args.entry(name).or_insert_with(|| json!([]));
            if let Some(a) = list.as_array_mut() {
                a.push(v);
            }
        } else if args.insert(name, v).is_some() {
            return Err(format!("--{flag} is given twice"));
        }
    }
    let Some(owner) = owner else {
        return Err("name the owner it is for".into());
    };
    for r in input["required"].as_array().into_iter().flatten() {
        if let Some(r) = r.as_str()
            && !args.contains_key(r)
        {
            return Err(format!("--{} is required", r.replace('_', "-")));
        }
    }
    Ok((owner, Value::Object(args)))
}

/// One value of the type `p` declares.
fn value(p: &Value, raw: &str) -> Result<Value, String> {
    if let Some(options) = p.get("enum").and_then(Value::as_array) {
        return options
            .iter()
            .find(|o| o.as_str() == Some(raw))
            .cloned()
            .ok_or_else(|| {
                let all: Vec<&str> = options.iter().filter_map(Value::as_str).collect();
                format!("one of {}", all.join(", "))
            });
    }
    match p["type"].as_str().unwrap_or("string") {
        "integer" => {
            let n: i64 = raw.parse().map_err(|_| "a whole number".to_string())?;
            let min = p["minimum"].as_i64().unwrap_or(i64::MIN);
            let max = p["maximum"].as_i64().unwrap_or(i64::MAX);
            if !(min..=max).contains(&n) {
                return Err(format!("from {min} to {max}"));
            }
            Ok(json!(n))
        }
        "number" => raw
            .parse::<f64>()
            .map(|n| json!(n))
            .map_err(|_| "a number".to_string()),
        "boolean" => match raw {
            "true" => Ok(json!(true)),
            "false" => Ok(json!(false)),
            _ => Err("true or false".into()),
        },
        _ => Ok(json!(raw)),
    }
}

/// A result in the form its action declares: `lines`, one line an item
/// (a list's items, an object's fields), or `json`, as JSON.
fn print(result: &Value, form: &str) -> Vec<String> {
    let one = |v: &Value| match v {
        Value::String(s) => s.clone(),
        other => other.to_string(),
    };
    match (form, result) {
        ("lines", Value::Array(items)) if items.is_empty() => vec!["(none)".into()],
        ("lines", Value::Array(items)) => items.iter().map(one).collect(),
        ("lines", Value::Object(fields)) => fields
            .iter()
            .map(|(k, v)| format!("{k}: {}", one(v)))
            .collect(),
        ("lines", other) => vec![one(other)],
        _ => serde_json::to_string_pretty(result)
            .unwrap_or_default()
            .lines()
            .map(str::to_string)
            .collect(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::host::fake::FakeHttp;
    use crate::secrets::Secrets;
    use std::cell::RefCell;
    use std::rc::Rc;

    fn dir(name: &str) -> std::path::PathBuf {
        let d = std::env::temp_dir().join(format!("sesh-commands-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        crate::secrets::ensure_private_dir(&d).unwrap();
        let mut s = Secrets::default();
        s.fill_missing().unwrap();
        s.save(&d).unwrap();
        d
    }

    /// What the gateway lists: one feature with two commands.
    fn listed() -> Value {
        json!({"features": [{"id": "notes", "about": "Notes the person keeps.", "actions": [
            {"id": "list", "about": "Lists the notes.", "print": "lines", "change": false,
             "input": {"type": "object", "properties": {
                "limit": {"type": "integer", "minimum": 1, "maximum": 50},
                "kind": {"type": "string", "enum": ["note", "scrap"]}}}},
            {"id": "add", "about": "Adds a note.", "print": "json", "change": true,
             "input": {"type": "object", "required": ["text"], "properties": {
                "text": {"type": "string"}, "pinned": {"type": "boolean"},
                "tags": {"type": "array", "items": {"type": "string"}}}}}]}]})
    }

    /// What the gateway was asked to run: each address and body.
    type Ran = Rc<RefCell<Vec<(String, Value)>>>;

    /// A gateway that lists `listed()` and records what it was asked to run.
    fn gateway(answer: (u16, Value)) -> (FakeHttp, Ran) {
        let ran = Rc::new(RefCell::new(vec![]));
        let r = ran.clone();
        let http = FakeHttp::new(move |method, url, body| {
            if method == "GET" {
                assert!(url.ends_with("/admin/commands"), "{url}");
                return (200, listed());
            }
            r.borrow_mut()
                .push((url.to_string(), body.cloned().unwrap_or(Value::Null)));
            answer.clone()
        });
        (http, ran)
    }

    fn w(s: &str) -> Vec<String> {
        s.split_whitespace().map(str::to_string).collect()
    }

    #[test]
    fn it_runs_a_command_the_gateway_lists_with_checked_arguments() {
        let d = dir("run");
        let (http, ran) = gateway((200, json!({"result": {"id": 7}})));
        let out = run(
            &d,
            &http,
            &w("notes add ana --text milk --pinned --tags a --tags b"),
        )
        .unwrap();
        assert_eq!(out, ["{", "  \"id\": 7", "}"]);
        let (url, body) = ran.borrow()[0].clone();
        assert!(url.ends_with("/admin/commands/notes/add"), "{url}");
        assert_eq!(
            body,
            json!({"owner": "ana", "args": {"text": "milk", "pinned": true, "tags": ["a", "b"]}})
        );
        // Printed as the action declares: lines.
        let (http, ran) = gateway((200, json!({"result": ["one", {"id": 2}]})));
        let out = run(&d, &http, &w("notes list ana --limit=5 --kind note")).unwrap();
        assert_eq!(out, ["one", "{\"id\":2}"]);
        assert_eq!(
            ran.borrow()[0].1["args"],
            json!({"limit": 5, "kind": "note"})
        );
    }

    #[test]
    fn a_card_an_action_asks_with_is_printed_for_the_owner_alone() {
        // L-SEC-015 (the CLI's half: the operator's link to the card where
        // the person types a login, which the CLI never sees)
        let d = dir("cards");
        let (http, _) = gateway((
            200,
            json!({"result": {"requested": true}, "cards": ["https://sesh.example/p/core/login/g1#s3cret"]}),
        ));
        let out = run(&d, &http, &w("notes add ana --text x")).unwrap();
        assert_eq!(
            out.last().unwrap(),
            "https://sesh.example/p/core/login/g1#s3cret"
        );
        assert!(out[out.len() - 2].contains("to ana only"), "{out:?}");
    }

    #[test]
    fn it_refuses_what_the_action_doesnt_declare_before_asking_to_run_it() {
        let d = dir("check");
        for (words, want) in [
            ("notes add ana", "--text is required"),
            ("notes add --text x", "name the owner it is for"),
            ("notes add ana --text x --owner ben", "no argument --owner"),
            ("notes list ana --limit 99", "--limit: from 1 to 50"),
            ("notes list ana --limit many", "--limit: a whole number"),
            ("notes list ana --kind other", "--kind: one of note, scrap"),
            ("notes add ana ben --text x", "\"ben\" is one word too many"),
            ("notes add ana --text x --text y", "--text is given twice"),
            ("notes forget ana", "notes has no command forget"),
            (
                "memo list ana",
                "no feature named memo has commands; the gateway's are: notes",
            ),
        ] {
            let (http, ran) = gateway((200, json!({})));
            let e = run(&d, &http, &w(words)).unwrap_err().to_string();
            assert!(e.contains(want), "{words}: {e}");
            assert!(ran.borrow().is_empty(), "{words}: nothing was run");
        }
    }

    #[test]
    fn it_lists_a_features_commands_and_one_commands_arguments() {
        let d = dir("help");
        let (http, _) = gateway((200, json!({})));
        let out = run(&d, &http, &w("notes")).unwrap();
        assert_eq!(out[0], "notes: Notes the person keeps.");
        assert!(
            out.iter()
                .any(|l| l.contains("add") && l.contains("Adds a note."))
        );
        let out = run(&d, &http, &w("notes add --help")).unwrap();
        assert!(
            out.iter()
                .any(|l| l.contains("--text") && l.contains("(required)"))
        );
        assert!(
            out.iter()
                .any(|l| l.contains("--pinned") && l.contains("boolean"))
        );
    }

    #[test]
    fn it_prints_a_cards_link_for_one_owner_as_the_gateway_issues_it() {
        let d = dir("card");
        let asked: Ran = Rc::new(RefCell::new(vec![]));
        let a = asked.clone();
        let http = FakeHttp::new(move |_, url, body| {
            a.borrow_mut()
                .push((url.to_string(), body.cloned().unwrap_or(Value::Null)));
            if url.ends_with("/admin/cards/notes/nope") {
                return (404, json!({"message": "no such card"}));
            }
            (
                200,
                json!({"path": "/p/notes/list/g1", "secret": "s3cret",
                    "address": "https://cards.example/p/notes/list/g1#s3cret"}),
            )
        });
        let out = card(&d, &http, "notes", "list", "ana", None).unwrap();
        assert_eq!(out[1], "https://cards.example/p/notes/list/g1#s3cret");
        assert!(out[0].contains("ana"));
        let (url, body) = asked.borrow()[0].clone();
        assert!(url.ends_with("/admin/cards/notes/list"), "{url}");
        assert_eq!(body, json!({"owner": "ana"}));
        card(&d, &http, "notes", "list", "ana", Some("7")).unwrap();
        assert_eq!(asked.borrow()[1].1, json!({"owner": "ana", "about": "7"}));
        let e = card(&d, &http, "notes", "nope", "ana", None).unwrap_err();
        assert_eq!(e.to_string(), "notes has no card named nope");
        assert_eq!(out.len(), 2, "nothing more unless the gateway says");
        // specs/096 FR-011: what the page does, when the gateway says:
        // one printable line of its words, or nothing.
        for (says, printed) in [
            (json!("The page walks them through it."), true),
            (json!("two\nlines \u{1b}[31m"), false),
            (json!(""), false),
            (json!(7), false),
        ] {
            let said = says.clone();
            let http = FakeHttp::new(move |_, _, _| {
                (
                    200,
                    json!({"address": "https://cards.example/p/core/connect/g1#s", "says": said}),
                )
            });
            let out = card(&d, &http, "google_calendar", "connect", "ana", None).unwrap();
            assert_eq!(out.len(), if printed { 3 } else { 2 }, "{says}");
            if printed {
                assert_eq!(out[2], "The page walks them through it.");
            }
        }
    }

    #[test]
    fn it_says_what_the_gateway_refused() {
        let d = dir("refused");
        let (http, _) = gateway((404, json!({"message": "no such user"})));
        let e = run(&d, &http, &w("notes add zed --text x")).unwrap_err();
        assert_eq!(e.to_string(), "no user named zed; see `sesh user list`");
        let (http, _) = gateway((400, json!({"message": "the text is too long"})));
        let e = run(&d, &http, &w("notes add ana --text x")).unwrap_err();
        assert_eq!(e.to_string(), "the text is too long");
        let (http, _) = gateway((401, json!({})));
        let e = run(&d, &http, &w("notes add ana --text x")).unwrap_err();
        assert!(e.to_string().contains("admin token"));
    }
}
