//! The gate (specs/093 FR-001 to FR-009, FR-033; ADR 0089 d1, d2):
//! every tool result an agent receives is read here first, in code.
//!
//! - **One call** ([`Kernel::gated`], specs/117 FR-017, ADR 0111 d10):
//!   whoever makes a tool call for an agent (an action's tool, `execute`,
//!   the executor's `/call`, a run's look) hands the gate the future that
//!   makes it. The gate takes the call's place first, makes it, reads
//!   what came back and settles the place, by one rule for every caller.
//!   Its steps (`reserve`, `settle`, the line for closed calls) are
//!   private here (`every_tool_result_passes_one_gate_call`,
//!   `principles.rs`).
//! - **One label a result** ([`label`]), from the call's outcome and the
//!   gate's own record of the run (`run_calls`), never from a model:
//!   `failed`, `asked`, `empty`, `repeat`, `cut` or `none`, the first
//!   that fits.
//! - **The gateway's lines** ([`lines`]): fixed words, first in the
//!   result, before the header that marks the rest as untrusted data. No
//!   word of a line comes from an agent or from outside; a line holds no
//!   `{` and no `[`, so it is never read as the result's JSON.
//! - **The calls of a sitting.** A sitting is one run. The gateway counts
//!   its calls from `run_calls` ([`reserve`]): a call takes its place
//!   before it is made, so two made at once can't both be the last, and a
//!   restart loses no count. With none left, or once one call has brought
//!   back one result three times, calls are closed: each further one is
//!   answered with the closed line, kept as `closed` and not made.
//! - **The tool that takes long work** (`Feature::takes`) is named in
//!   the lines, is never counted and still works once calls are closed.
//!   A refusal of it gets no label: its answer is already the gateway's
//!   line.
//!
//! The gate changes nothing about outside text (FR-006): what a result
//! holds stays under the untrusted header, as before.

use super::{UNTRUSTED_HEADER, cap_text, tool_name};
use crate::core::asks::{canonical, sha256_hex};
use crate::core::cx::RunId;
use crate::core::data::{self, Error, Rows};
use crate::core::declare::{Does, Feature, InStep};
use crate::core::kernel::Kernel;
use crate::core::runs::Run;
use serde_json::{Value, json};

/// What the gate makes of one result.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Label {
    Failed,
    Asked,
    Empty,
    Repeat,
    Cut,
    None,
}

impl Label {
    pub fn as_str(self) -> &'static str {
        match self {
            Label::Failed => "failed",
            Label::Asked => "asked",
            Label::Empty => "empty",
            Label::Repeat => "repeat",
            Label::Cut => "cut",
            Label::None => "none",
        }
    }

    /// The line the model reads for it; an ask's own words are in its
    /// result, as before.
    pub fn line(self) -> Option<&'static str> {
        match self {
            Label::Failed => Some(FAILED),
            Label::Empty => Some(EMPTY),
            Label::Repeat => Some(REPEAT),
            Label::Cut => Some(CUT),
            Label::Asked | Label::None => None,
        }
    }
}

pub const FAILED: &str =
    "This call failed. It did not happen. Try another way or say you could not.";
pub const EMPTY: &str = "Nothing was found. Say so or try other words. Do not fill it in yourself.";
pub const CUT: &str = "Only the first part is shown. Ask for a narrower part if you need more.";
pub const REPEAT: &str = "You already made this call and got this result. Use it.";
pub const TWO_LEFT: &str = "Two calls are left this sitting.";
const CLOSED: &str = "No more calls this sitting. Reply with what you have.";
/// Every further call of a run whose plan waits for the person (FR-015).
pub const WITH: &str = "The plan is with your owner. Reply to them now in one line.";
/// Every further call of a run a job has taken over (FR-015).
pub const TAKEN: &str = "The job has started. Reply to your owner in one line.";
const HAND_OVER: &str = "This is taking more than one sitting. Reply with what you have.";

/// The closed line; with the tool that takes long work when the run may
/// hand over to it.
pub fn closed(tool: Option<&str>) -> String {
    match tool {
        Some(t) => format!(
            "No more calls this sitting. Hand over the rest with {t}, or reply with what you have."
        ),
        None => CLOSED.into(),
    }
}

/// The hand-over line (FR-033).
pub fn hand_over(tool: Option<&str>) -> String {
    match tool {
        Some(t) => format!(
            "This is taking more than one sitting. Hand over the steps that are left with {t}, or reply with what you have."
        ),
        None => HAND_OVER.into(),
    }
}

/// What the gate knows of a call once its result is back.
#[derive(Clone, Copy, Debug, Default)]
pub struct Seen {
    /// Refused or errored.
    pub failed: bool,
    /// It waits for the person's yes.
    pub asked: bool,
    /// A read whose result holds nothing.
    pub empty: bool,
    /// Earlier calls of this run with the same tool, the same arguments
    /// and the same result.
    pub earlier: i64,
    /// Longer than the room for it.
    pub cut: bool,
}

/// The one label: the first of failed, asked, empty, repeat, cut and
/// none that fits (FR-002). So a failed call made again is still
/// `failed` and an empty read made again is still `empty`.
pub fn label(s: &Seen) -> Label {
    if s.failed {
        Label::Failed
    } else if s.asked {
        Label::Asked
    } else if s.empty {
        Label::Empty
    } else if s.earlier > 0 {
        Label::Repeat
    } else if s.cut {
        Label::Cut
    } else {
        Label::None
    }
}

/// The core's own rule for a result that holds nothing (FR-004): null,
/// an empty text, an empty list, or an object whose lists are all empty
/// and that has no text of its own.
pub fn empty(v: &Value) -> bool {
    match v {
        Value::Null => true,
        Value::String(s) => s.trim().is_empty(),
        Value::Array(a) => a.is_empty(),
        Value::Object(m) => {
            let mut lists = 0;
            for x in m.values() {
                match x {
                    Value::Array(a) if a.is_empty() => lists += 1,
                    Value::Array(_) => return false,
                    Value::String(s) if !s.trim().is_empty() => return false,
                    _ => {}
                }
            }
            lists > 0
        }
        Value::Bool(_) | Value::Number(_) => false,
    }
}

/// For a feature's own rule: `v[key]` is a list with nothing in it.
pub fn no_rows(v: &Value, key: &str) -> bool {
    v.get(key)
        .and_then(Value::as_array)
        .is_some_and(Vec::is_empty)
}

/// For a feature's own rule: `v[key]` is missing, null or a blank text.
pub fn no_text(v: &Value, key: &str) -> bool {
    match v.get(key) {
        None | Some(Value::Null) => true,
        Some(Value::String(s)) => s.trim().is_empty(),
        Some(_) => false,
    }
}

/// For a feature's own rule: the core's rule, unless the result says
/// there is more than it shows (`more`, or a count in `left_out`).
pub fn nothing_and_no_more(v: &Value) -> bool {
    empty(v)
        && v.get("more") != Some(&Value::Bool(true))
        && v.get("left_out").and_then(Value::as_u64).unwrap_or(0) == 0
}

/// For a feature's own rule: what a card shows the person
/// (`core/shown.rs`) with no row in any of its lists.
pub fn nothing_shown(v: &Value) -> bool {
    let lists: Vec<&Vec<Value>> = v
        .get("summary")
        .and_then(Value::as_object)
        .into_iter()
        .flat_map(|m| m.values())
        .filter_map(Value::as_array)
        .collect();
    !lists.is_empty()
        && lists.iter().all(|l| l.is_empty())
        && v.get("left_out").and_then(Value::as_u64).unwrap_or(0) == 0
}

/// Whether a result says it is only the first part: an object whose
/// `cut`, `more` or `truncated` is `true` (`contracts/feature.md`).
pub fn says_cut(v: &Value) -> bool {
    ["cut", "more", "truncated"]
        .iter()
        .any(|k| v.get(k) == Some(&Value::Bool(true)))
}

/// A run's sitting as the gate holds it: its calls, and what its lines
/// may name.
#[derive(Clone, Debug, PartialEq)]
pub struct Sitting {
    /// The calls a sitting may make.
    pub calls: i64,
    /// The call whose result carries the hand-over line; none in a run
    /// that can't hand over (a job's own).
    pub hand_over: Option<i64>,
    /// The tool that takes long work, where the agent is granted one and
    /// this run may hand over to it.
    pub tool: Option<String>,
}

/// The gateway's lines for one result, in their order (FR-003): the
/// label's line, the hand-over line, "Two calls are left this sitting."
/// and the closed line. `n` is this call's place among the sitting's
/// counted calls (none for a call that isn't counted); `shut` says this
/// call closed the sitting by repeating.
pub fn lines(label: Label, n: Option<i64>, shut: bool, s: &Sitting) -> Vec<String> {
    let mut out: Vec<String> = label.line().map(String::from).into_iter().collect();
    let Some(n) = n else {
        if shut {
            out.push(closed(s.tool.as_deref()));
        }
        return out;
    };
    if s.hand_over == Some(n) && label != Label::Cut && n < s.calls {
        out.push(hand_over(s.tool.as_deref()));
    }
    if s.calls - n == 2 && !shut {
        out.push(TWO_LEFT.into());
    }
    if n >= s.calls || shut {
        out.push(closed(s.tool.as_deref()));
    }
    out
}

/// A result's text: the gateway's lines, then the rest.
pub fn with_lines(lines: &[String], rest: &str) -> String {
    if lines.is_empty() {
        return rest.to_string();
    }
    format!("{}\n{rest}", lines.join("\n"))
}

/// The most of a result the gate keeps with its record.
pub const HELD_MAX: usize = 600;

/// The most of a call's arguments the gate keeps with its record.
pub const ARGS_MAX: usize = 300;

/// The first part of a result, as the gate keeps it.
pub fn held(v: &Value) -> String {
    v.to_string().chars().take(HELD_MAX).collect()
}

/// The tool an agent's call named, as the gate records it.
#[derive(Clone)]
pub struct Tool {
    /// The registry's ids; empty for a name that is no action's.
    pub feature: &'static str,
    pub action: &'static str,
    /// Its result is something read (a read action).
    pub reads: bool,
    /// The tool that takes long work: not counted, never closed, and a
    /// refusal of it is the gateway's own line.
    pub takes: bool,
    /// A script: not a call of its own (its calls are counted), but not
    /// started once calls are closed.
    script: bool,
    /// A call a script made (`/call`): in a job's run it takes no place
    /// in the sitting, the script's own budget bounds it (specs/102
    /// FR-001).
    pub from_script: bool,
    /// The hash of the tool and its arguments.
    pub call: String,
    /// The first part of its arguments, kept with a held result.
    args: String,
    found: Option<&'static Feature>,
}

impl Tool {
    /// The tool `feature`.`action` of `registry`, called with `args`.
    pub fn of(registry: &[&'static Feature], feature: &str, action: &str, args: &Value) -> Tool {
        let found = registry.iter().copied().find(|f| f.id == feature);
        let act = found.and_then(|f| f.offers.actions.iter().find(|a| a.id == action));
        let written = canonical(args);
        let call = sha256_hex(&format!("{feature}.{action}\n{written}"));
        let args = written.chars().take(ARGS_MAX).collect();
        match (found, act) {
            (Some(f), Some(a)) => Tool {
                feature: f.id,
                action: a.id,
                // A read, or a change that only reads (FR-066).
                reads: match &a.does {
                    Does::Read => true,
                    Does::Change(c) => c.in_step == InStep::Reads,
                },
                takes: f.background.takes.is_some_and(|t| t.hands(a.id)),
                script: false,
                from_script: false,
                call,
                args,
                found: Some(f),
            },
            _ => Tool {
                feature: "",
                action: "",
                reads: false,
                takes: false,
                script: false,
                from_script: false,
                call,
                args,
                found: None,
            },
        }
    }

    /// A script (`execute`) of `code`.
    pub fn script(code: &str) -> Tool {
        Tool {
            feature: "",
            action: super::EXECUTE,
            reads: false,
            takes: false,
            script: true,
            from_script: false,
            call: sha256_hex(&format!("{}\n{code}", super::EXECUTE)),
            args: String::new(),
            found: None,
        }
    }

    /// Whether this call's result holds nothing: by its action's own
    /// rule where the feature declares one (a change that only reads may),
    /// else, for a read, by the core's.
    pub fn empty(&self, v: &Value) -> bool {
        let declared = self
            .found
            .and_then(|f| f.offers.empties.iter().find(|e| e.action == self.action));
        match declared {
            Some(e) => e.when.is_some_and(|when| when(v)),
            None => self.reads && empty(v),
        }
    }
}

/// Whether a result is the core's answer that the person has been
/// asked.
pub fn asked(v: &Value) -> bool {
    v.get("asked") == Some(&Value::Bool(true)) && v.get("ask").is_some()
}

/// A call's place in its sitting, taken before it is made.
#[derive(Clone, Copy, Debug)]
struct Place {
    id: i64,
    /// Its place among the counted calls; none when it isn't counted.
    n: Option<i64>,
}

/// What the gate says before a call.
#[derive(Debug)]
enum Before {
    /// The call is kept as closed and not made.
    Closed(Shut),
    Go(Place),
}

/// Why a call is not made.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Shut {
    /// The sitting's calls are used up, or one repeated too often.
    Calls,
    /// A plan of this run waits for the person's answer (FR-015).
    With,
    /// A job took this run's work over (FR-015).
    Taken,
}

/// Takes `tool`'s place in `run`'s sitting, or finds calls closed. The
/// run's row is locked meanwhile, so calls made at once are counted one
/// after another.
async fn reserve(
    rows: &Rows<'_>,
    run: &Run,
    tool: &Tool,
    calls: i64,
    taking: &[String],
    own_budget: bool,
    now: i64,
) -> Result<Before, Error> {
    let locked = rows
        .query_opt(
            "SELECT taken_by FROM runs WHERE id = $1 FOR UPDATE",
            &[&run.id.0],
        )
        .await?;
    let taken: Option<String> = match &locked {
        Some(r) => data::col(r, "taken_by")?,
        None => None,
    };
    // A plan put to the person in this run that still waits for them.
    let with = crate::core::asks::pending_in_run_for(rows, run.id.0, taking).await?;
    let stop = if taken.is_some() {
        Some(Shut::Taken)
    } else if with {
        Some(Shut::With)
    } else {
        None
    };
    let r = rows
        .query_one(
            "SELECT count(*) FILTER (WHERE counts) AS made, coalesce(bool_or(shut), false) AS shut \
             FROM run_calls WHERE run = $1",
            &[&run.id.0],
        )
        .await?;
    let (made, shut): (i64, bool) = (data::col(&r, "made")?, data::col(&r, "shut")?);
    let stop = stop.or((!tool.takes && (shut || made >= calls)).then_some(Shut::Calls));
    let closed = stop.is_some();
    // A script with a budget of its own spends that, not the sitting's
    // (specs/102 FR-001); elsewhere a script's calls take their places
    // (specs/093 FR-003).
    let budgeted = tool.from_script && own_budget;
    let counts = !tool.takes && !tool.script && !budgeted && !closed;
    let row = rows
        .query_one(
            "INSERT INTO run_calls (owner, run, at, feature, action, reads, counts, call, label) \
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9) RETURNING id",
            &[
                &run.owner.as_str(),
                &run.id.0,
                &now,
                &tool.feature,
                &tool.action,
                &tool.reads,
                &counts,
                &tool.call,
                &closed.then_some("closed"),
            ],
        )
        .await?;
    if let Some(why) = stop {
        return Ok(Before::Closed(why));
    }
    Ok(Before::Go(Place {
        id: data::col(&row, "id")?,
        n: counts.then_some(made + 1),
    }))
}

/// What came back from a call, as the gate reads it.
struct Back {
    failed: bool,
    asked: bool,
    /// The result, or a refusal's words.
    result: Value,
    /// The answer is already the gateway's own line: it gets no label.
    line: bool,
    cut: bool,
    /// Keep the first part of the result with the record.
    hold: bool,
}

/// What a call came back with, as whoever made it hands it to the gate.
pub struct Made {
    /// It was refused or broke; a script, that it ended in an error.
    pub failed: bool,
    /// The result; a refusal's words; a script's whole reply.
    pub result: Value,
    /// The core's words about what the call did.
    pub told: Vec<String>,
    /// The agent's news since its last result.
    pub notices: Vec<String>,
}

impl Made {
    /// A call the kernel answered.
    pub fn of(o: crate::core::cx::Outcome) -> Made {
        Made {
            failed: false,
            result: o.result,
            told: o.told.iter().map(|w| w.text()).collect(),
            notices: o.notices.iter().map(|w| w.text()).collect(),
        }
    }

    /// A call that was refused or broke, with why.
    pub fn failed(why: String) -> Made {
        Made {
            failed: true,
            result: Value::String(why),
            told: vec![],
            notices: vec![],
        }
    }
}

/// What the gate gives back for one call ([`Kernel::gated`]).
pub enum Gated {
    /// Calls are closed: the call is kept as closed and was not made.
    /// The gateway's line for why.
    Closed(String),
    /// The gate's record could not be written: nothing is made
    /// unrecorded.
    NoRecord,
    /// Whoever made the call gave it up: nothing came back.
    Dropped,
    Back {
        failed: bool,
        label: Label,
        /// The gateway's lines, the label's own first where it has one.
        lines: Vec<String>,
        /// The result; a refusal's words; a script's whole reply.
        result: Value,
        /// What the core said the call did, each thing once.
        told: Vec<String>,
        notices: Vec<String>,
        /// Longer than its room: what the agent reads is its first part.
        cut: bool,
    },
}

/// What an agent reads under the untrusted header: the result with what
/// the core said of it (a script's reply holds its own result).
pub fn body(tool: &Tool, result: &Value, told: &[String], notices: &[String]) -> Value {
    let mut body = if tool.script {
        result.clone()
    } else {
        json!({"result": result})
    };
    if !told.is_empty() {
        body["told"] = json!(told);
    }
    if !notices.is_empty() {
        body["notices"] = json!(notices);
    }
    body
}

/// The header that marks what follows as untrusted data, and the body
/// under it, cut to `room` where one is given.
pub fn shown(
    tool: &Tool,
    result: &Value,
    told: &[String],
    notices: &[String],
    room: Option<usize>,
) -> String {
    let all = format!("{UNTRUSTED_HEADER}\n{}", body(tool, result, told, notices));
    match room {
        Some(room) => cap_text(all, room),
        None => all,
    }
}

/// Labels the call at `place` from what came back and the run's
/// record, and keeps it: the label, and whether this call closed the
/// sitting by repeating (the third time one call brought back one
/// result, FR-005).
async fn settle(
    rows: &Rows<'_>,
    run: RunId,
    tool: &Tool,
    place: Place,
    back: &Back,
) -> Result<(Label, bool), Error> {
    let result = sha256_hex(&canonical(&back.result));
    let r = rows
        .query_one(
            "SELECT count(*) AS n FROM run_calls \
             WHERE run = $1 AND call = $2 AND result = $3 AND id < $4",
            &[&run.0, &tool.call, &result, &place.id],
        )
        .await?;
    let earlier: i64 = data::col(&r, "n")?;
    // What the tool that takes long work answers is the gateway's own
    // words either way: it is never failed, empty, a repeat or cut.
    let label = if back.asked && tool.takes {
        Label::Asked
    } else if back.line || tool.takes {
        Label::None
    } else {
        label(&Seen {
            failed: back.failed,
            asked: back.asked,
            empty: !back.failed && !back.asked && tool.empty(&back.result),
            earlier,
            cut: back.cut || (!back.failed && says_cut(&back.result)),
        })
    };
    // The tool that takes long work never closes a sitting.
    let shut = earlier >= 2 && !tool.takes;
    let keep = back.hold && !back.failed;
    let held = keep.then(|| held(&back.result));
    let args = keep.then_some(tool.args.as_str());
    rows.execute(
        "UPDATE run_calls SET label = $2, result = $3, shut = $4, held = $5, args = $6 \
         WHERE id = $1",
        &[&place.id, &label.as_str(), &result, &shut, &held, &args],
    )
    .await?;
    Ok((label, shut))
}

impl Kernel {
    /// `run`'s sitting for `agent`: the calls it may make and what the
    /// gate's lines may name. A sitting of work a feature already holds
    /// hands nothing over.
    pub(in crate::core) fn sitting(&self, agent: &sesh_core::Agent, run: &Run) -> Sitting {
        let hands_over = self.sittings_of(run).is_none();
        let tool = self
            .registry
            .iter()
            .filter(|f| agent.features.iter().any(|g| g == f.id))
            .find_map(|f| f.background.takes.map(|t| tool_name(f.id, t.start)))
            .filter(|_| hands_over);
        Sitting {
            calls: self.settings.calls,
            hand_over: hands_over.then_some(self.settings.hand_over),
            tool,
        }
    }

    /// A script's own deadline and call limit in `run`, where the
    /// feature whose sitting it is declares them (`Sittings::script`),
    /// from that feature's settings: none in any other run, where the
    /// agent surface's own hold.
    pub(in crate::core) fn script_budget(&self, run: &Run) -> Option<(std::time::Duration, u32)> {
        let (f, sittings) = self.sittings_of(run)?;
        let script = sittings.script?;
        let section = crate::core::cx::Section::of(self, f);
        Some((
            std::time::Duration::from_secs(section.count(script.secs) as u64),
            section.count(script.calls) as u32,
        ))
    }

    /// Whether the gate keeps the first part of each result of `run`: a
    /// background run's, and a chat's when its agent may hand the work
    /// over (FR-034).
    pub(in crate::core) fn holds(&self, agent: &sesh_core::Agent, run: &Run) -> bool {
        !run.is_chat()
            || self
                .registry
                .iter()
                .any(|f| f.background.takes.is_some() && agent.features.iter().any(|g| g == f.id))
    }

    /// One tool call of `agent`'s in `run`, through the gate: the only
    /// way a call takes its place, is labelled and is kept (specs/117
    /// FR-017). `make` makes the call, and is awaited only once the
    /// call has its place; `None` from it is a call given up.
    ///
    /// `room` is what the agent's reply has for this result where it
    /// will be cut to it, and none where nothing cuts it. `written` is
    /// the call's own arguments: an address the call wrote is not
    /// counted as one it read.
    pub(in crate::core) async fn gated<F>(
        &self,
        agent: &sesh_core::Agent,
        run: &Run,
        tool: &Tool,
        room: Option<usize>,
        written: &str,
        make: F,
    ) -> Gated
    where
        F: std::future::Future<Output = Option<Made>>,
    {
        let place = match self.gate_before(run, tool).await {
            Ok(Before::Go(place)) => place,
            Ok(Before::Closed(why)) => return Gated::Closed(self.shut_line(agent, run, why)),
            Err(_) => return Gated::NoRecord,
        };
        let Some(made) = make.await else {
            return Gated::Dropped;
        };
        // What the core said of the call, each thing once.
        let mut told: Vec<String> = vec![];
        for t in made.told {
            if !told.contains(&t) {
                told.push(t);
            }
        }
        // A refusal's words stand alone; anything else is read under
        // the header, where it may be longer than its room.
        let refused = made.failed && !tool.script;
        let (cut, judged) = if refused {
            (false, made.result.clone())
        } else {
            let body = body(tool, &made.result, &told, &made.notices);
            let all = format!("{UNTRUSTED_HEADER}\n{body}");
            let cut = room.is_some_and(|room| all.len() > room);
            if !tool.script {
                // The addresses the agent read this turn, but none it
                // wrote in the call: a link to one opens (specs/090
                // FR-003). A script's output is the agent's own: what
                // it read was noted as each of its calls returned.
                let read = match room {
                    Some(room) => cap_text(all, room),
                    None => all,
                };
                self.reads.note_except(run.id.0, &read, written);
            }
            (
                cut,
                if tool.script {
                    body
                } else {
                    made.result.clone()
                },
            )
        };
        let back = Back {
            failed: made.failed,
            asked: !made.failed && !tool.script && asked(&made.result),
            // A refusal of the tool that takes long work is already the
            // gateway's line and gets no label (specs/093 FR-009).
            line: refused && tool.takes,
            cut,
            hold: !made.failed && !tool.script && self.holds(agent, run),
            result: judged,
        };
        let (label, lines) = self.gate_after(agent, run, tool, place, back).await;
        Gated::Back {
            failed: made.failed,
            label,
            lines,
            result: made.result,
            told,
            notices: made.notices,
            cut,
        }
    }

    /// The gate's place for a call of `tool` in `run`.
    async fn gate_before(&self, run: &Run, tool: &Tool) -> Result<Before, Error> {
        let (calls, now) = (self.settings.calls, self.now());
        let own_budget = self.script_budget(run).is_some();
        let (r, t) = (run.clone(), tool.clone());
        let taking: Vec<String> = self
            .registry
            .iter()
            .flat_map(|f| {
                f.background
                    .takes
                    .into_iter()
                    .flat_map(move |t| t.all().map(move |a| tool_name(f.id, a)))
            })
            .collect();
        self.in_tx(&run.owner, |rows| {
            Box::pin(async move { reserve(&rows, &r, &t, calls, &taking, own_budget, now).await })
        })
        .await
    }

    /// The gateway's line for a call that is not made.
    fn shut_line(&self, agent: &sesh_core::Agent, run: &Run, why: Shut) -> String {
        match why {
            Shut::Calls => closed(self.sitting(agent, run).tool.as_deref()),
            Shut::With => WITH.into(),
            Shut::Taken => TAKEN.into(),
        }
    }

    /// The gate's lines for what came back from the call at `place`,
    /// the label's line first where it has one. The call was made, so a
    /// record that can't be written costs the result its lines, never
    /// its truth.
    async fn gate_after(
        &self,
        agent: &sesh_core::Agent,
        run: &Run,
        tool: &Tool,
        place: Place,
        back: Back,
    ) -> (Label, Vec<String>) {
        let (id, t) = (run.id, tool.clone());
        let done = self
            .in_tx(&run.owner, |rows| {
                Box::pin(async move { settle(&rows, id, &t, place, &back).await })
            })
            .await;
        match done {
            Ok((label, shut)) => (
                label,
                lines(label, place.n, shut, &self.sitting(agent, run)),
            ),
            Err(e) => {
                tracing::warn!(run = run.id.0, error = %e, "the gate could not keep a call's label");
                (Label::None, vec![])
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn seen() -> Seen {
        Seen::default()
    }

    #[test]
    fn each_label_comes_from_the_outcome_and_the_record() {
        // FR-002: one test a label.
        assert_eq!(label(&seen()), Label::None);
        assert_eq!(
            label(&Seen {
                failed: true,
                ..seen()
            }),
            Label::Failed
        );
        assert_eq!(
            label(&Seen {
                asked: true,
                ..seen()
            }),
            Label::Asked
        );
        assert_eq!(
            label(&Seen {
                empty: true,
                ..seen()
            }),
            Label::Empty
        );
        assert_eq!(
            label(&Seen {
                earlier: 1,
                ..seen()
            }),
            Label::Repeat
        );
        assert_eq!(
            label(&Seen {
                cut: true,
                ..seen()
            }),
            Label::Cut
        );
    }

    #[test]
    fn when_several_fit_the_first_of_the_order_is_the_label() {
        // FR-002: failed, asked, empty, repeat, cut, none. A failed call
        // made again is still failed; an empty read made again is still
        // empty.
        let all = Seen {
            failed: true,
            asked: true,
            empty: true,
            earlier: 2,
            cut: true,
        };
        assert_eq!(label(&all), Label::Failed);
        assert_eq!(
            label(&Seen {
                failed: false,
                ..all
            }),
            Label::Asked
        );
        assert_eq!(
            label(&Seen {
                failed: false,
                asked: false,
                ..all
            }),
            Label::Empty
        );
        assert_eq!(
            label(&Seen {
                earlier: 1,
                cut: true,
                ..seen()
            }),
            Label::Repeat
        );
    }

    #[test]
    fn nothing_found_is_null_an_empty_text_an_empty_list_or_only_empty_lists() {
        // FR-004, the core's own rule.
        for v in [
            json!(null),
            json!(""),
            json!("  \n"),
            json!([]),
            json!({"results": []}),
            json!({"results": [], "more": false, "left_out": 0}),
            json!({"free": [], "unchecked": []}),
        ] {
            assert!(empty(&v), "{v}");
        }
        for v in [
            json!("a"),
            json!(0),
            json!(false),
            json!([null]),
            json!({}),
            json!({"saved": true}),
            json!({"results": [], "note": "try other words"}),
            json!({"results": [1], "other": []}),
            json!({"text": "a page", "links": []}),
        ] {
            assert!(!empty(&v), "{v}");
        }
    }

    #[test]
    fn a_result_says_it_is_only_the_first_part() {
        assert!(says_cut(&json!({"rows": [1], "cut": true})));
        assert!(says_cut(&json!({"events": [], "more": true})));
        assert!(says_cut(&json!({"markdown": "a", "truncated": true})));
        assert!(!says_cut(&json!({"rows": [1], "cut": false, "more": 3})));
        assert!(!says_cut(&json!([{"cut": true}])));
    }

    #[test]
    fn a_features_own_rule_is_built_from_a_few_parts() {
        assert!(no_rows(&json!({"items": [], "feed": "The Pier"}), "items"));
        assert!(!no_rows(&json!({"items": [1]}), "items"));
        assert!(!no_rows(&json!({"feed": "x"}), "items"));
        assert!(no_text(&json!({"text": " "}), "text") && no_text(&json!({}), "text"));
        assert!(!no_text(&json!({"text": "a"}), "text"));
        assert!(nothing_and_no_more(&json!({"events": [], "more": false})));
        assert!(!nothing_and_no_more(&json!({"events": [], "more": true})));
        assert!(!nothing_and_no_more(&json!({"threads": [], "left_out": 2})));
        assert!(nothing_shown(
            &json!({"summary": {"count": 0, "rows": []}, "left_out": 0})
        ));
        assert!(!nothing_shown(
            &json!({"summary": {"rows": [1]}, "left_out": 0})
        ));
        assert!(!nothing_shown(
            &json!({"summary": {"rows": []}, "left_out": 3})
        ));
        assert!(!nothing_shown(
            &json!({"summary": {"count": 0}, "left_out": 0})
        ));
    }

    fn sitting(tool: Option<&str>, hand_over: Option<i64>) -> Sitting {
        Sitting {
            calls: 10,
            hand_over,
            tool: tool.map(String::from),
        }
    }

    #[test]
    fn the_lines_of_one_result_come_in_their_order() {
        // FR-003: the label's line, the hand-over line, two left, closed.
        let s = Sitting {
            calls: 8,
            hand_over: Some(6),
            tool: Some("job_start".into()),
        };
        assert_eq!(
            lines(Label::Empty, Some(6), false, &s),
            vec![
                EMPTY.to_string(),
                hand_over(Some("job_start")),
                TWO_LEFT.to_string()
            ]
        );
        // A call that closes the sitting by repeating says so last.
        assert_eq!(
            lines(Label::Repeat, Some(6), true, &s),
            vec![
                REPEAT.to_string(),
                hand_over(Some("job_start")),
                closed(Some("job_start"))
            ]
        );
        assert_eq!(
            lines(Label::Failed, Some(8), false, &s),
            vec![FAILED.to_string(), closed(Some("job_start"))]
        );
        assert!(lines(Label::None, Some(1), false, &s).is_empty());
        assert!(lines(Label::Asked, Some(2), false, &s).is_empty());
    }

    #[test]
    fn the_hand_over_line_comes_once_and_not_on_a_cut_result() {
        // FR-033.
        let with = sitting(Some("job_start"), Some(6));
        assert_eq!(
            lines(Label::None, Some(6), false, &with),
            vec![
                "This is taking more than one sitting. Hand over the steps that are left with \
                 job_start, or reply with what you have."
                    .to_string()
            ]
        );
        for n in [1, 5, 7] {
            assert!(lines(Label::None, Some(n), false, &with).is_empty(), "{n}");
        }
        assert_eq!(
            lines(Label::Cut, Some(6), false, &with),
            vec![CUT.to_string()]
        );
        // An agent with no feature that takes long work is not told of a
        // tool; a job's own run is told nothing.
        assert_eq!(
            lines(Label::None, Some(6), false, &sitting(None, Some(6))),
            vec!["This is taking more than one sitting. Reply with what you have.".to_string()]
        );
        assert!(lines(Label::None, Some(6), false, &sitting(None, None)).is_empty());
    }

    #[test]
    fn two_left_then_closed() {
        // FR-008.
        let s = sitting(None, None);
        assert_eq!(
            lines(Label::None, Some(8), false, &s),
            vec![TWO_LEFT.to_string()]
        );
        assert!(lines(Label::None, Some(9), false, &s).is_empty());
        assert_eq!(
            lines(Label::None, Some(10), false, &s),
            vec!["No more calls this sitting. Reply with what you have.".to_string()]
        );
        assert_eq!(
            closed(Some("job_start")),
            "No more calls this sitting. Hand over the rest with job_start, or reply with what \
             you have."
        );
        // A call that isn't counted carries no line of the count.
        assert!(lines(Label::None, None, false, &s).is_empty());
    }

    #[test]
    fn a_line_is_the_gateways_fixed_words_and_never_reads_as_json() {
        // FR-003, FR-006: no word of a line comes from an agent or from
        // outside. The only slot is a tool's name, from the registry.
        let mut all: Vec<String> = [FAILED, EMPTY, CUT, REPEAT, TWO_LEFT]
            .iter()
            .map(|s| s.to_string())
            .collect();
        for tool in [None, Some("job_start")] {
            all.push(closed(tool));
            all.push(hand_over(tool));
        }
        for l in &all {
            assert!(!l.contains(['{', '[', '\n']), "{l}");
            assert!(l.ends_with('.'), "{l}");
        }
        // The result's content never moves above the lines.
        assert_eq!(
            with_lines(&[EMPTY.into(), TWO_LEFT.into()], "header\n[]"),
            format!("{EMPTY}\n{TWO_LEFT}\nheader\n[]")
        );
        assert_eq!(with_lines(&[], "header\n[]"), "header\n[]");
    }

    #[test]
    fn the_first_part_of_a_result_is_kept_short() {
        let long = json!({"text": "é".repeat(2000)});
        assert_eq!(held(&long).chars().count(), HELD_MAX);
        assert_eq!(held(&json!([1])), "[1]");
    }
}
