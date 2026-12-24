//! A plan as an agent hands it over (specs/093 FR-011 to FR-013,
//! FR-032): its shape checked before anyone is asked, each refusal one
//! fixed line; whether it is long work at all; and the steps as they
//! will run, the gateway's Final Review last.
//!
//! Nothing here reads a database or a model: what a tool is, is asked
//! through [`Tools`].

use schemars::JsonSchema;
use serde::Deserialize;
use serde_json::Value;
use sesh_gateway_core::cards::model::words::Slot;
use sesh_gateway_core::declare::Words;
use sesh_gateway_core::runs::Stands;

/// What a step is for.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
pub enum Asked {
    Find,
    Do,
    Ask,
    Wait,
    Write,
}

// One step of a plan, as the agent gives it. (No doc comment: it would
// be listed with the tool on every turn and says nothing the tool doesn't.)
#[derive(Clone, Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Step {
    /// find looks things up, do makes one change, ask asks your owner, wait waits, write writes up.
    pub kind: Asked,
    #[schemars(length(min = 1, max = 60))]
    pub title: String,
    /// One line on what the step is for.
    #[schemars(length(min = 1, max = 200))]
    pub about: String,
    /// A do step: the tool that makes its change. A wait step: a read to repeat until it brings something.
    #[schemars(length(min = 1, max = 128))]
    pub tool: Option<String>,
    /// A wait step's read: its arguments, as JSON text.
    #[schemars(length(min = 2, max = 1000))]
    pub args: Option<String>,
    /// A wait step: the hours to wait.
    #[schemars(range(min = 1, max = 168))]
    pub hours: Option<u32>,
    /// An ask step: the question for your owner.
    #[schemars(length(min = 1, max = 300))]
    pub question: Option<String>,
}

/// `job_start`'s arguments.
#[derive(Clone, Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Start {
    /// What your owner asked for, in their words.
    #[schemars(length(min = 1, max = 2000))]
    pub request: String,
    /// Two to seven steps, in order. sesh adds a Final Review last.
    #[schemars(length(max = 12))]
    pub steps: Vec<Step>,
}

/// A step's kind as it is kept: an agent's five, and the gateway's own.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Find,
    Do,
    Ask,
    Wait,
    Write,
    Final,
}

impl Kind {
    pub fn as_str(self) -> &'static str {
        match self {
            Kind::Find => "find",
            Kind::Do => "do",
            Kind::Ask => "ask",
            Kind::Wait => "wait",
            Kind::Write => "write",
            Kind::Final => "final",
        }
    }

    pub fn parse(s: &str) -> Option<Kind> {
        [
            Kind::Find,
            Kind::Do,
            Kind::Ask,
            Kind::Wait,
            Kind::Write,
            Kind::Final,
        ]
        .into_iter()
        .find(|k| k.as_str() == s)
    }

    /// Whether a model does it: one run a sitting.
    pub fn sits(self) -> bool {
        matches!(self, Kind::Find | Kind::Do | Kind::Write | Kind::Final)
    }
}

/// The title of the step the gateway adds.
pub const FINAL_REVIEW: &str = "Final Review";

/// One step as it will run.
#[derive(Clone, Debug, PartialEq)]
pub struct Planned {
    pub kind: Kind,
    pub title: String,
    pub about: String,
    pub tool: Option<String>,
    pub args: Option<Value>,
    pub hours: Option<u32>,
    pub question: Option<String>,
}

/// What a plan may name: the calling agent's own tools.
pub trait Tools {
    /// How the tool `name` stands in a job; `None` when it is no tool
    /// of the agent's.
    fn stands(&self, name: &str) -> Option<Stands>;
    /// Whether the tool `name` takes `args`.
    fn takes(&self, name: &str, args: &Value) -> bool;
}

pub const SMALL: Words =
    Words::new("This is small. Do it now. If the person must choose, ask in your reply.");

fn not_taken(template: &'static str, n: usize) -> Words {
    Words::fill(template, vec![Slot::Num(n as i64)])
}

/// A wait step's arguments as the read takes them: a JSON object, or
/// none given.
fn read_args(text: Option<&str>) -> Option<Value> {
    match text {
        None => Some(Value::Object(Default::default())),
        Some(t) => serde_json::from_str::<Value>(t)
            .ok()
            .filter(Value::is_object),
    }
}

/// The steps of `plan` as they will run, or the one line that says why
/// it was not taken (FR-012). `most` is the most steps a plan may have.
pub fn shape(plan: &[Step], most: usize, tools: &dyn Tools) -> Result<Vec<Planned>, Words> {
    if plan.len() < 2 || plan.len() > most {
        return Err(Words::fill(
            "The plan was not taken. A plan has 2 to {} steps.",
            vec![Slot::Num(most as i64)],
        ));
    }
    let mut out = Vec::with_capacity(plan.len() + 1);
    for (i, s) in plan.iter().enumerate() {
        let n = i + 1;
        let bare = s.tool.is_none() && s.args.is_none() && s.hours.is_none();
        match s.kind {
            Asked::Find | Asked::Write => {
                if !bare || s.question.is_some() {
                    return Err(not_taken(
                        "The plan was not taken. Step {} takes only a kind, a title and a description.",
                        n,
                    ));
                }
            }
            Asked::Do => {
                let Some(tool) = s.tool.as_deref() else {
                    return Err(not_taken(
                        "The plan was not taken. Step {} is a do step and must name the tool that makes the change.",
                        n,
                    ));
                };
                if tools.stands(tool) != Some(Stands::Bound) {
                    return Err(not_taken(
                        "The plan was not taken. Step {} is a do step and must name a tool of yours that makes a change.",
                        n,
                    ));
                }
                if s.args.is_some() || s.hours.is_some() || s.question.is_some() {
                    return Err(not_taken(
                        "The plan was not taken. Step {} is a do step and takes only its tool's name beside its title and description.",
                        n,
                    ));
                }
            }
            Asked::Ask => {
                if s.question.is_none() {
                    return Err(not_taken(
                        "The plan was not taken. Step {} is an ask step and must give the question.",
                        n,
                    ));
                }
                if !bare {
                    return Err(not_taken(
                        "The plan was not taken. Step {} is an ask step and takes only its question beside its title and description.",
                        n,
                    ));
                }
            }
            Asked::Wait => {
                if s.question.is_some() || s.hours.is_some() == s.tool.is_some() {
                    return Err(not_taken(
                        "The plan was not taken. Step {} is a wait step and must give hours, from 1 to 168, or one read to repeat.",
                        n,
                    ));
                }
                if let Some(tool) = s.tool.as_deref() {
                    let args = read_args(s.args.as_deref());
                    let reads = matches!(tools.stands(tool), Some(Stands::Read | Stands::Reads));
                    if !reads || !args.is_some_and(|a| tools.takes(tool, &a)) {
                        return Err(not_taken(
                            "The plan was not taken. Step {} is a wait step and its tool must be a read of yours, with arguments that read takes.",
                            n,
                        ));
                    }
                } else if s.args.is_some() {
                    return Err(not_taken(
                        "The plan was not taken. Step {} is a wait step and gives arguments with no read to repeat.",
                        n,
                    ));
                }
            }
        }
        out.push(Planned {
            kind: match s.kind {
                Asked::Find => Kind::Find,
                Asked::Do => Kind::Do,
                Asked::Ask => Kind::Ask,
                Asked::Wait => Kind::Wait,
                Asked::Write => Kind::Write,
            },
            title: s.title.trim().to_string(),
            about: s.about.trim().to_string(),
            tool: s.tool.clone(),
            args: match (s.kind, &s.tool) {
                (Asked::Wait, Some(_)) => read_args(s.args.as_deref()),
                _ => None,
            },
            hours: s.hours,
            question: s.question.as_ref().map(|q| q.trim().to_string()),
        });
    }
    // The gateway's Final Review writes the result: a plan's own last
    // write step would only write it twice (FR-013).
    if out.last().is_some_and(|s| s.kind == Kind::Write) {
        out.pop();
    }
    out.push(Planned {
        kind: Kind::Final,
        title: FINAL_REVIEW.to_string(),
        about: String::new(),
        tool: None,
        args: None,
        hours: None,
        question: None,
    });
    Ok(out)
}

/// Whether a plan is long work: it waits for something, or looks up or
/// changes three things or more. An `ask` or a `write` step makes none
/// (FR-032).
pub fn long(steps: &[Planned]) -> bool {
    steps.iter().any(|s| s.kind == Kind::Wait)
        || steps
            .iter()
            .filter(|s| matches!(s.kind, Kind::Find | Kind::Do))
            .count()
            >= 3
}

/// The plan as the person reads it on the start card: one step a line,
/// its title, what it is for and what the step does beyond looking, with
/// a tab between (`Shows::Steps`). The agent's own words, outside text
/// on the card.
pub fn lines(steps: &[Planned]) -> String {
    steps
        .iter()
        .map(|s| {
            let under = match s.kind {
                Kind::Final => return FINAL_REVIEW.to_string(),
                Kind::Find | Kind::Write => None,
                Kind::Do => Some(format!(
                    "Changes something with {}",
                    s.tool.as_deref().unwrap_or_default()
                )),
                Kind::Ask => Some(format!(
                    "Asks you \"{}\"",
                    s.question.as_deref().unwrap_or_default()
                )),
                Kind::Wait => Some(match (s.hours, &s.tool) {
                    (Some(1), _) => "Waits 1 hour".to_string(),
                    (Some(h), _) => format!("Waits {h} hours"),
                    (None, tool) => format!(
                        "Waits until {} brings something",
                        tool.as_deref().unwrap_or_default()
                    ),
                }),
            };
            [Some(s.title.clone()), Some(s.about.clone()), under]
                .into_iter()
                .flatten()
                .map(|p| p.replace(['\n', '\r', '\t'], " "))
                .collect::<Vec<_>>()
                .join("\t")
        })
        .collect::<Vec<_>>()
        .join("\n")
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    struct Fake;

    impl Tools for Fake {
        fn stands(&self, name: &str) -> Option<Stands> {
            match name {
                "list_add" => Some(Stands::Bound),
                "web_search" => Some(Stands::Read),
                "browser_read" => Some(Stands::Reads),
                "memory_remember" => Some(Stands::Note),
                _ => None,
            }
        }

        fn takes(&self, name: &str, args: &Value) -> bool {
            name == "web_search" && args.get("query").is_some()
                || name == "browser_read" && args.get("url").is_some()
        }
    }

    fn step(kind: &str, extra: Value) -> Step {
        let mut v = json!({"kind": kind, "title": "A title", "about": "What it is for."});
        for (k, x) in extra.as_object().unwrap() {
            v[k] = x.clone();
        }
        serde_json::from_value(v).unwrap()
    }

    fn find() -> Step {
        step("find", json!({}))
    }

    fn refused(plan: &[Step]) -> String {
        shape(plan, 7, &Fake).unwrap_err().text()
    }

    #[test]
    fn each_bad_plan_is_answered_with_its_line() {
        // FR-011, FR-012.
        assert_eq!(
            refused(&[find()]),
            "The plan was not taken. A plan has 2 to 7 steps."
        );
        assert_eq!(
            refused(&vec![find(); 8]),
            "The plan was not taken. A plan has 2 to 7 steps."
        );
        assert_eq!(
            refused(&[find(), step("do", json!({}))]),
            "The plan was not taken. Step 2 is a do step and must name the tool that makes the change."
        );
        // A read, a change that only reads, a note of sesh's own and an
        // unknown tool are not a do step's tool.
        for tool in ["web_search", "browser_read", "memory_remember", "nope"] {
            assert_eq!(
                refused(&[step("do", json!({"tool": tool})), find()]),
                "The plan was not taken. Step 1 is a do step and must name a tool of yours that makes a change.",
                "{tool}"
            );
        }
        assert_eq!(
            refused(&[find(), step("do", json!({"tool": "list_add", "hours": 2}))]),
            "The plan was not taken. Step 2 is a do step and takes only its tool's name beside its title and description."
        );
        assert_eq!(
            refused(&[find(), find(), step("ask", json!({}))]),
            "The plan was not taken. Step 3 is an ask step and must give the question."
        );
        assert_eq!(
            refused(&[
                step("ask", json!({"question": "Which?", "tool": "list_add"})),
                find()
            ]),
            "The plan was not taken. Step 1 is an ask step and takes only its question beside its title and description."
        );
        assert_eq!(
            refused(&[step("find", json!({"tool": "web_search"})), find()]),
            "The plan was not taken. Step 1 takes only a kind, a title and a description."
        );
        assert_eq!(
            refused(&[find(), step("write", json!({"question": "Why?"}))]),
            "The plan was not taken. Step 2 takes only a kind, a title and a description."
        );
        let wait = "The plan was not taken. Step 1 is a wait step and must give hours, from 1 to 168, or one read to repeat.";
        assert_eq!(refused(&[step("wait", json!({})), find()]), wait);
        assert_eq!(
            refused(&[
                step(
                    "wait",
                    json!({"hours": 2, "tool": "web_search", "args": r#"{"query":"x"}"#})
                ),
                find()
            ]),
            wait
        );
        let read = "The plan was not taken. Step 1 is a wait step and its tool must be a read of yours, with arguments that read takes.";
        for (tool, args) in [
            ("list_add", r#"{"text":"x"}"#),
            ("nope", "{}"),
            ("web_search", r#"{"q":"x"}"#),
            ("web_search", "not json"),
            ("web_search", r#"["query"]"#),
        ] {
            assert_eq!(
                refused(&[step("wait", json!({"tool": tool, "args": args})), find()]),
                read,
                "{tool}"
            );
        }
        assert_eq!(
            refused(&[
                step("wait", json!({"hours": 2, "args": r#"{"query":"x"}"#})),
                find()
            ]),
            "The plan was not taken. Step 1 is a wait step and gives arguments with no read to repeat."
        );
    }

    #[test]
    fn a_good_plan_runs_as_given_with_final_review_last() {
        // FR-011, FR-013.
        let plan = [
            find(),
            step("ask", json!({"question": " Which one? "})),
            step("wait", json!({"hours": 24})),
            step(
                "wait",
                json!({"tool": "browser_read", "args": r#"{"url":"https://a.example"}"#}),
            ),
            step("do", json!({"tool": "list_add"})),
        ];
        let steps = shape(&plan, 7, &Fake).unwrap();
        assert_eq!(steps.len(), 6);
        assert_eq!(
            steps.iter().map(|s| s.kind).collect::<Vec<_>>(),
            vec![
                Kind::Find,
                Kind::Ask,
                Kind::Wait,
                Kind::Wait,
                Kind::Do,
                Kind::Final
            ]
        );
        assert_eq!(steps[1].question.as_deref(), Some("Which one?"));
        assert_eq!(steps[2].hours, Some(24));
        assert_eq!(steps[3].args, Some(json!({"url": "https://a.example"})));
        assert_eq!(steps[4].tool.as_deref(), Some("list_add"));
        assert_eq!(steps[5].title, "Final Review");
        // A plan's own last write step is left out; one elsewhere stays.
        let steps = shape(
            &[
                find(),
                step("write", json!({})),
                find(),
                step("write", json!({})),
            ],
            7,
            &Fake,
        )
        .unwrap();
        assert_eq!(
            steps.iter().map(|s| s.kind).collect::<Vec<_>>(),
            vec![Kind::Find, Kind::Write, Kind::Find, Kind::Final]
        );
        // The plan as the person reads it.
        let shown = lines(&shape(&plan, 7, &Fake).unwrap());
        assert_eq!(
            shown.lines().collect::<Vec<_>>(),
            vec![
                "A title\tWhat it is for.",
                "A title\tWhat it is for.\tAsks you \"Which one?\"",
                "A title\tWhat it is for.\tWaits 24 hours",
                "A title\tWhat it is for.\tWaits until browser_read brings something",
                "A title\tWhat it is for.\tChanges something with list_add",
                "Final Review",
            ]
        );
    }

    #[test]
    fn a_plan_is_long_work_when_it_waits_or_has_three_finds_or_changes() {
        // FR-032.
        let long_ = |plan: &[Step]| long(&shape(plan, 7, &Fake).unwrap());
        let do_ = || step("do", json!({"tool": "list_add"}));
        let ask = || step("ask", json!({"question": "Which?"}));
        let write = || step("write", json!({}));
        assert!(long_(&[find(), find(), find()]));
        assert!(long_(&[find(), do_(), do_()]));
        assert!(long_(&[find(), step("wait", json!({"hours": 1}))]));
        assert!(!long_(&[find(), find()]));
        assert!(!long_(&[find(), do_(), write()]));
        // An ask or a write step makes no plan a job.
        assert!(!long_(&[
            find(),
            ask(),
            write(),
            ask(),
            do_(),
            write(),
            write()
        ]));
        assert!(!long_(&[ask(), write()]));
    }
}
