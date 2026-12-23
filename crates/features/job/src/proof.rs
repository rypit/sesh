//! What proves a step (specs/093 FR-016, FR-021, FR-034): read only
//! from what the gate and the record kept of the job's runs, never from
//! a model's words. Nothing here reads a database.
//!
//! - `find`: a read of the step's came back with a result the job did
//!   not already hold. A failed or empty read is never proof, and
//!   neither is the same result from the same tool, whatever the
//!   arguments.
//! - `do`: the step's tool ran in the step and its outcome is done; a
//!   tool whose reply doesn't show its change took effect (a page's
//!   click or submit) needs, after it, a read in the step that brought
//!   back something new: somebody looked (specs/105 FR-006).
//! - `write`: the step has a note.
//! - Final Review: its run ended with a reply.
//! - `ask` and `wait` are proven by what the person and the clock did
//!   (`moves`).

use serde::{Deserialize, Serialize};
use sesh_gateway_core::cards::model::words::Slot;
use sesh_gateway_core::declare::Words;
use sesh_gateway_core::takes::{Call, Made};

/// What the record showed for a proven step, as it is kept.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "by", rename_all = "lowercase")]
pub enum Proof {
    /// Reads that brought back something new: how many, how many of
    /// those before the job started, and how many came back empty or
    /// failed.
    Find {
        new: u32,
        before: u32,
        empty: u32,
    },
    /// The step's tool ran and its outcome is done; `looked` when its
    /// tool doesn't confirm and a read after it showed the result.
    Do {
        tool: String,
        before: bool,
        #[serde(default)]
        looked: bool,
    },
    /// The person answered.
    Ask,
    /// The time passed.
    Waited {
        hours: u32,
    },
    /// A look came back with something in it.
    Arrived,
    Wrote,
    Result,
}

impl Proof {
    /// The gateway's words for it, each part a phrase (the page joins
    /// them with ", "; a do step's tool is said before its words).
    pub fn words(&self) -> Vec<Words> {
        let n =
            |template: &'static str, n: u32| Words::fill(template, vec![Slot::Num(i64::from(n))]);
        match self {
            Proof::Find { new, before, empty } => {
                let mut out = vec![if *new == 1 {
                    Words::new("1 read brought back something new")
                } else {
                    n("{} reads brought back something new", *new)
                }];
                if *before > 0 {
                    out.push(n("{} of them before the job started", *before));
                }
                if *empty > 0 {
                    out.push(n("{} came back empty or failed", *empty));
                }
                out
            }
            Proof::Do { before, looked, .. } => {
                let mut out = vec![Words::new(if *before {
                    "done before the job started"
                } else {
                    "done"
                })];
                if *looked {
                    out.push(Words::new("and the result was looked at"));
                }
                out
            }
            Proof::Ask => vec![Words::new("the person answered")],
            Proof::Waited { hours: 1 } => vec![Words::new("waited 1 hour")],
            Proof::Waited { hours } => vec![n("waited {} hours", *hours)],
            Proof::Arrived => vec![Words::new("something arrived")],
            Proof::Wrote => vec![Words::new("wrote a note")],
            Proof::Result => vec![Words::new("wrote the result")],
        }
    }

    /// As the job page says it.
    pub fn text(&self) -> String {
        let words = self
            .words()
            .iter()
            .map(Words::text)
            .collect::<Vec<_>>()
            .join(", ");
        match self {
            Proof::Do { tool, .. } => format!("{tool} {words}"),
            _ => words,
        }
    }
}

/// Why a try did not count, as it is kept.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Why {
    NoNew,
    NotMade,
    NoNote,
    Declined,
    NoAnswer,
    NoArrival,
    /// Its run failed before it ended.
    Broke,
    /// Final Review's run ended with no reply.
    NoResult,
    /// A change whose reply doesn't show it took effect, and nobody
    /// looked at the result (specs/105 FR-006).
    NotLooked,
}

impl Why {
    pub fn as_str(self) -> &'static str {
        match self {
            Why::NoNew => "no_new",
            Why::NotMade => "not_made",
            Why::NoNote => "no_note",
            Why::Declined => "declined",
            Why::NoAnswer => "no_answer",
            Why::NoArrival => "no_arrival",
            Why::Broke => "broke",
            Why::NoResult => "no_result",
            Why::NotLooked => "not_looked",
        }
    }

    pub fn parse(s: &str) -> Option<Why> {
        [
            Why::NoNew,
            Why::NotMade,
            Why::NoNote,
            Why::Declined,
            Why::NoAnswer,
            Why::NoArrival,
            Why::Broke,
            Why::NoResult,
            Why::NotLooked,
        ]
        .into_iter()
        .find(|w| w.as_str() == s)
    }

    /// The gateway's words for it.
    pub fn words(self) -> Words {
        Words::new(match self {
            Why::NoNew => "no read brought back anything new",
            Why::NotMade => "the step's tool did not make its change",
            Why::NoNote => "nothing was written",
            Why::Declined => "the person said no to what it asked",
            Why::NoAnswer => "the question was not answered in time",
            Why::NoArrival => "nothing arrived in time",
            Why::Broke => "its run failed before it ended",
            Why::NoResult => "no result was written",
            Why::NotLooked => {
                "the change was made, but nobody looked at the result; look at it before saying it is done"
            }
        })
    }
}

/// Whether call `i` of `all` (a job's calls, oldest first) is a read
/// that brought back a result the job did not hold before it.
fn new_at(all: &[Call], i: usize) -> bool {
    let c = &all[i];
    c.reads
        && matches!(c.label.as_str(), "none" | "cut")
        && !c.result.is_empty()
        && !all[..i]
            .iter()
            .any(|e| e.tool == c.tool && e.result == c.result)
}

/// A find step's proof from the job's calls: those of `runs` are the
/// step's, and `taken` is the run the plan was handed over in.
pub fn find(all: &[Call], runs: &[i64], taken: Option<i64>) -> Result<Proof, Why> {
    let (mut new, mut before, mut empty) = (0, 0, 0);
    for (i, c) in all.iter().enumerate() {
        if !runs.contains(&c.run) || !c.reads {
            continue;
        }
        if new_at(all, i) {
            new += 1;
            if Some(c.run) == taken {
                before += 1;
            }
        } else if matches!(c.label.as_str(), "failed" | "empty") {
            empty += 1;
        }
    }
    if new == 0 {
        return Err(Why::NoNew);
    }
    Ok(Proof::Find { new, before, empty })
}

/// A do step's proof from the job's record: `tool` ran in one of the
/// step's `runs` and its outcome is done. A change the job had made
/// already (the guard answered the step's call, FR-038) is its proof
/// too: it can't be made again. When none of its done entries
/// confirms (its reply doesn't show it took effect), a read among the
/// step's `calls` after the tool's last change must have brought back
/// something new (specs/105 FR-006).
pub fn made(
    all: &[Made],
    calls: &[Call],
    runs: &[i64],
    taken: Option<i64>,
    tool: &str,
) -> Result<Proof, Why> {
    let of_tool = |m: &&Made| m.tool == tool;
    let mut done: Vec<&Made> = all
        .iter()
        .filter(of_tool)
        .filter(|m| runs.contains(&m.run) && m.outcome == "done")
        .collect();
    let repeated = all
        .iter()
        .filter(of_tool)
        .any(|m| runs.contains(&m.run) && m.outcome == "repeated");
    if done.is_empty() && repeated {
        done = all
            .iter()
            .filter(of_tool)
            .filter(|m| m.outcome == "done")
            .collect();
    }
    if done.is_empty() {
        return Err(Why::NotMade);
    }
    let looked = !done.iter().any(|m| m.confirms);
    if looked {
        let after = calls
            .iter()
            .rposition(|c| c.tool == tool && !c.reads)
            .map_or(0, |i| i + 1);
        let saw = (after..calls.len()).any(|i| runs.contains(&calls[i].run) && new_at(calls, i));
        if !saw {
            return Err(Why::NotLooked);
        }
    }
    Ok(Proof::Do {
        tool: tool.to_string(),
        before: done.iter().all(|m| Some(m.run) == taken),
        looked,
    })
}

/// A write step's proof: it has a note (its links were checked when its
/// run's reply was).
pub fn wrote(note: &str) -> Result<Proof, Why> {
    if note.trim().is_empty() {
        Err(Why::NoNote)
    } else {
        Ok(Proof::Wrote)
    }
}

/// What one run did, for the rule that gives a step another sitting
/// (FR-021): the calls it had counted, and how many of its reads
/// brought back something new.
pub fn sitting(all: &[Call], run: i64) -> (i64, u32) {
    let counted = all.iter().filter(|c| c.run == run && c.counts).count() as i64;
    let new = (0..all.len())
        .filter(|&i| all[i].run == run && new_at(all, i))
        .count() as u32;
    (counted, new)
}

/// The note the gateway writes for a step whose run ended with no reply
/// (FR-020): the tools called and how many results came back.
pub fn note_from(all: &[Call], runs: &[i64]) -> String {
    let mut tools: Vec<&str> = vec![];
    let mut results = 0;
    for c in all.iter().filter(|c| runs.contains(&c.run)) {
        if c.label == "closed" {
            continue;
        }
        if !tools.contains(&c.tool.as_str()) {
            tools.push(&c.tool);
        }
        if matches!(c.label.as_str(), "none" | "cut" | "repeat") {
            results += 1;
        }
    }
    if tools.is_empty() {
        return "No reply was written, and no tool was called.".to_string();
    }
    format!(
        "No reply was written. Tools called: {}. Results that came back: {results}.",
        tools.join(", ")
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn call(id: i64, run: i64, tool: &str, label: &str, result: &str) -> Call {
        Call {
            id,
            run,
            tool: tool.into(),
            reads: true,
            counts: true,
            label: label.into(),
            result: result.into(),
            held: None,
            args: None,
        }
    }

    #[test]
    fn a_find_step_is_proven_only_by_a_read_that_brought_back_something_new() {
        // FR-016.
        // A failed or an empty read is never proof.
        let all = [
            call(1, 5, "web_search", "failed", ""),
            call(2, 5, "web_search", "empty", "e0"),
        ];
        assert_eq!(find(&all, &[5], None), Err(Why::NoNew));
        // A result, whole or cut, is; what came back empty or failed is
        // counted beside it.
        let all = [
            call(1, 5, "web_search", "failed", ""),
            call(2, 5, "web_search", "empty", "e0"),
            call(3, 5, "web_search", "none", "aa"),
            call(4, 5, "wiki_read", "cut", "bb"),
        ];
        assert_eq!(
            find(&all, &[5], None),
            Ok(Proof::Find {
                new: 2,
                before: 0,
                empty: 2
            })
        );
        // The same result from the same tool is one the job holds,
        // whatever the arguments, from this step or an earlier one; the
        // same result from another tool is new.
        let all = [
            call(1, 4, "web_search", "none", "aa"),
            call(2, 5, "web_search", "none", "aa"),
            call(3, 5, "web_search", "repeat", "aa"),
        ];
        assert_eq!(find(&all, &[5], None), Err(Why::NoNew));
        let mut other = all.to_vec();
        other.push(call(4, 5, "wiki_search", "none", "aa"));
        assert!(find(&other, &[5], None).is_ok());
        // A change's call, an ask and a closed call prove nothing.
        let mut change = call(1, 5, "list_add", "none", "aa");
        change.reads = false;
        let all = [
            change,
            call(2, 5, "browser_read", "asked", "cc"),
            call(3, 5, "web_search", "closed", ""),
        ];
        assert_eq!(find(&all, &[5], None), Err(Why::NoNew));
        // Another step's reads are not this one's.
        let all = [call(1, 4, "web_search", "none", "aa")];
        assert_eq!(find(&all, &[5], None), Err(Why::NoNew));
    }

    #[test]
    fn a_first_steps_proof_counts_what_was_made_before_the_job_and_says_so() {
        // FR-016, FR-034.
        let all = [
            call(1, 3, "web_search", "none", "aa"),
            call(2, 3, "web_search", "none", "bb"),
            call(3, 5, "web_search", "none", "cc"),
        ];
        let p = find(&all, &[3, 5], Some(3)).unwrap();
        assert_eq!(
            p,
            Proof::Find {
                new: 3,
                before: 2,
                empty: 0
            }
        );
        assert_eq!(
            p.text(),
            "3 reads brought back something new, 2 of them before the job started"
        );
        let made_ = [Made {
            run: 3,
            tool: "list_add".into(),
            outcome: "done".into(),
            confirms: true,
        }];
        let p = made(&made_, &[], &[3, 5], Some(3), "list_add").unwrap();
        assert_eq!(p.text(), "list_add done before the job started");
    }

    #[test]
    fn a_do_step_is_proven_only_by_its_own_tool_done_in_the_step() {
        // FR-016.
        let m = |run, tool: &str, outcome: &str| Made {
            run,
            tool: tool.into(),
            outcome: outcome.into(),
            confirms: true,
        };
        let all = [
            m(5, "list_add", "asked"),
            m(5, "list_add", "refused"),
            m(5, "list_remove", "done"),
            m(4, "list_add", "done"),
        ];
        assert_eq!(made(&all, &[], &[5], None, "list_add"), Err(Why::NotMade));
        let all = [m(5, "list_add", "asked"), m(5, "list_add", "done")];
        let p = made(&all, &[], &[5], None, "list_add").unwrap();
        assert_eq!(p.text(), "list_add done");
    }

    #[test]
    fn a_do_step_whose_tool_doesnt_confirm_needs_a_look() {
        // specs/105 FR-006, US4: a click that succeeded says only that the
        // page answered.
        let clicked = [Made {
            run: 5,
            tool: "browser_submit".into(),
            outcome: "done".into(),
            confirms: false,
        }];
        let change = |id, run| Call {
            reads: false,
            ..call(id, run, "browser_submit", "none", "s1")
        };
        // Made, and nothing read after it: not proven.
        let all = [call(1, 5, "browser_read", "none", "p0"), change(2, 5)];
        assert_eq!(
            made(&clicked, &all, &[5], None, "browser_submit"),
            Err(Why::NotLooked)
        );
        // A read after it that brought back the same page: still not.
        let all = [
            call(1, 5, "browser_read", "none", "p0"),
            change(2, 5),
            call(3, 5, "browser_read", "none", "p0"),
        ];
        assert_eq!(
            made(&clicked, &all, &[5], None, "browser_submit"),
            Err(Why::NotLooked)
        );
        // A read after it that brought something new, in a later sitting
        // of the step: proven, and the proof says it looked.
        let all = [
            call(1, 5, "browser_read", "none", "p0"),
            change(2, 5),
            call(3, 6, "browser_read", "none", "p1"),
        ];
        let p = made(&clicked, &all, &[5, 6], None, "browser_submit").unwrap();
        assert_eq!(
            p.text(),
            "browser_submit done, and the result was looked at"
        );
        // A look outside the step's sittings doesn't count.
        assert_eq!(
            made(&clicked, &all, &[5], None, "browser_submit"),
            Err(Why::NotLooked)
        );
        // A tool whose reply shows the change took effect needs no look.
        let sent = [Made {
            confirms: true,
            tool: "google_mail_send".into(),
            ..clicked[0].clone()
        }];
        let p = made(&sent, &[], &[5], None, "google_mail_send").unwrap();
        assert_eq!(p.text(), "google_mail_send done");
        assert_eq!(
            Why::NotLooked.words().text(),
            "the change was made, but nobody looked at the result; look at it before saying it is done"
        );
    }

    #[test]
    fn the_words_of_each_proof_are_the_gateways() {
        // FR-016, FR-017.
        let said = |p: Proof| p.text();
        assert_eq!(
            said(Proof::Find {
                new: 1,
                before: 0,
                empty: 0
            }),
            "1 read brought back something new"
        );
        assert_eq!(
            said(Proof::Find {
                new: 2,
                before: 0,
                empty: 3
            }),
            "2 reads brought back something new, 3 came back empty or failed"
        );
        assert_eq!(said(Proof::Ask), "the person answered");
        assert_eq!(said(Proof::Waited { hours: 1 }), "waited 1 hour");
        assert_eq!(said(Proof::Waited { hours: 24 }), "waited 24 hours");
        assert_eq!(said(Proof::Arrived), "something arrived");
        assert_eq!(said(Proof::Wrote), "wrote a note");
        assert_eq!(said(Proof::Result), "wrote the result");
        assert_eq!(wrote("  "), Err(Why::NoNote));
        assert_eq!(wrote("A note."), Ok(Proof::Wrote));
        // It is kept as it was found.
        let p = Proof::Find {
            new: 2,
            before: 1,
            empty: 0,
        };
        let kept = serde_json::to_string(&p).unwrap();
        assert_eq!(serde_json::from_str::<Proof>(&kept).unwrap(), p);
        for w in [
            Why::NoNew,
            Why::NotMade,
            Why::NoNote,
            Why::Declined,
            Why::NoAnswer,
            Why::NoArrival,
            Why::Broke,
            Why::NoResult,
        ] {
            assert_eq!(Why::parse(w.as_str()), Some(w));
        }
        assert_eq!(
            Why::NoNew.words().text(),
            "no read brought back anything new"
        );
    }

    #[test]
    fn a_sitting_is_counted_and_a_note_is_written_from_the_record() {
        // FR-020, FR-021.
        let mut free = call(4, 5, "job_start", "none", "zz");
        free.counts = false;
        free.reads = false;
        let all = [
            call(1, 4, "web_search", "none", "aa"),
            call(2, 5, "web_search", "none", "aa"),
            call(3, 5, "web_search", "none", "bb"),
            free,
            call(5, 5, "wiki_read", "failed", ""),
            call(6, 5, "wiki_read", "closed", ""),
        ];
        // The closed call is in the record and was not counted.
        let mut all = all.to_vec();
        all[5].counts = false;
        assert_eq!(sitting(&all, 5), (3, 1));
        assert_eq!(
            note_from(&all, &[5]),
            "No reply was written. Tools called: web_search, job_start, wiki_read. Results that came back: 3."
        );
        assert_eq!(
            note_from(&all, &[9]),
            "No reply was written, and no tool was called."
        );
    }
}
