//! The job page (specs/093 FR-019, "The job page"): what a step's run
//! is given, what a model-free test reads, and what `sesh job page`
//! prints. The gateway writes it from its rows and its record; the
//! request, titles, notes and held results on it are untrusted content,
//! and it reaches a run as such.

use super::plan::Kind;
use super::store::{Job, Step};
use sesh_gateway_core::takes::Call;

/// What a `do` step's page asks of the agent's reply (specs/105
/// FR-010): what shows the change was made.
pub const DO_LINE: &str = "When the change is made, say in your reply what shows it: an order or confirmation number, or whether a payment went through. If the page offers a receipt to download, download it.";

/// The longest a held result or a call's arguments is shown.
const HELD_MAX: usize = 200;

fn one_line(s: &str, max: usize) -> String {
    let flat: String = s
        .chars()
        .map(|c| if c.is_control() { ' ' } else { c })
        .collect();
    let flat = flat.split_whitespace().collect::<Vec<_>>().join(" ");
    if flat.chars().count() <= max {
        flat
    } else {
        let cut: String = flat.chars().take(max).collect();
        format!("{cut}…")
    }
}

fn mark(s: &Step) -> char {
    match s.state.as_str() {
        "proven" => 'x',
        "skipped" => '-',
        "stuck" => '!',
        _ => ' ',
    }
}

/// The last line of a step's page: the gateway's own words, which its
/// run is also told apart from the page.
pub fn last_line(job: &Job, steps: &[Step], calls: i64) -> String {
    if job.state != "running" {
        return String::new();
    }
    match steps.iter().find(|s| s.n == job.step).map(|s| s.kind) {
        Some(Kind::Final) => "Final Review has no tools. Write the result.".to_string(),
        Some(k) if k.sits() => format!("Do step {} only. You have {calls} calls.", job.step),
        _ => String::new(),
    }
}

/// The newest `held` results the record holds, one a line under their
/// heading; empty when it holds none.
fn results(calls: &[Call], held: usize) -> String {
    let kept: Vec<&Call> = calls.iter().filter(|c| c.held.is_some()).collect();
    if kept.is_empty() {
        return String::new();
    }
    let mut out = String::from("\nResults the record already holds\n");
    let from = kept.len().saturating_sub(held);
    for c in &kept[from..] {
        out.push_str(&format!(
            "- {} {} -> {}\n",
            c.tool,
            one_line(c.args.as_deref().unwrap_or("{}"), HELD_MAX),
            one_line(c.held.as_deref().unwrap_or_default(), HELD_MAX)
        ));
    }
    out
}

/// The page of a run the person continued (FR-035): what the sitting
/// that used up its calls looked up and found, and nothing else. The
/// person's message is not kept, so the page does not have it.
pub fn rest_page(calls: &[Call], held: usize) -> String {
    let mut out = String::from("# Unfinished work\n");
    out.push_str(
        "The sitting before this one used every call it had. What it looked up shows what the work is.\n",
    );
    let found = results(calls, held);
    if found.is_empty() {
        out.push_str("\nIts record holds no results.\n");
    } else {
        out.push_str(&found);
    }
    out
}

/// The page of `job` as it stands: `calls` are the job's calls, oldest
/// first; `held` is the most results shown; `sitting` is the calls a
/// sitting may make.
pub fn page(job: &Job, steps: &[Step], calls: &[Call], held: usize, sitting: i64) -> String {
    let mut out = String::from("# Job\n");
    out.push_str(&format!("Request: {}\n\n", one_line(&job.request, 2000)));
    let here = (job.state == "running").then_some(job.step);
    for s in steps {
        let mut line = match s.kind {
            Kind::Final => format!("{}. [{}] Final Review", s.n, mark(s)),
            k => format!(
                "{}. [{}] {:<5} {}",
                s.n,
                mark(s),
                k.as_str(),
                one_line(&s.title, 60)
            ),
        };
        if let (Kind::Do | Kind::Wait, Some(tool)) = (s.kind, &s.tool) {
            line.push_str(&format!(" ({tool})"));
        }
        if let Some(p) = &s.proof {
            line.push_str(&format!(" (proof: {})", p.text()));
        } else if s.state == "skipped" {
            line.push_str(" (skipped by the person)");
        }
        if Some(s.n) == here && s.kind.sits() && s.kind != Kind::Final {
            line.push_str("    <- do this step only");
        }
        out.push_str(&line);
        out.push('\n');
    }
    let current = steps.iter().find(|s| Some(s.n) == here);
    if let Some(s) = current.filter(|s| s.kind.sits() && s.kind != Kind::Final) {
        out.push_str(&format!("\nStep {}: {}\n", s.n, one_line(&s.about, 200)));
        if s.kind == Kind::Do {
            // What shows a change was made goes in the step's note
            // (specs/105 FR-010).
            out.push_str(DO_LINE);
            out.push('\n');
        }
        if let Some(why) = s.why.filter(|_| s.tries > 0) {
            out.push_str(&format!(
                "The last try did not count: {}.\n",
                why.words().text()
            ));
        }
    }
    let notes: Vec<&Step> = steps.iter().filter(|s| !s.note.is_empty()).collect();
    if !notes.is_empty() {
        out.push_str("\nNotes\n");
        for s in notes {
            let said = match s.kind {
                Kind::Ask => format!("The person answered: {}", one_line(&s.note, 300)),
                Kind::Wait => format!("What the last look brought: {}", one_line(&s.note, 300)),
                _ => one_line(&s.note, 1000),
            };
            out.push_str(&format!("- Step {}: {said}\n", s.n));
        }
    }
    out.push_str(&results(calls, held));
    let last = last_line(job, steps, sitting);
    if !last.is_empty() {
        out.push('\n');
        out.push_str(&last);
        out.push('\n');
    }
    out
}

#[cfg(test)]
mod tests {
    use super::super::proof::{Proof, Why};
    use super::*;

    fn step(n: i32, kind: Kind, title: &str) -> Step {
        Step {
            n,
            kind,
            title: title.into(),
            about: "What it is for.".into(),
            tool: None,
            args: None,
            hours: None,
            question: None,
            state: "open".into(),
            proof: None,
            note: String::new(),
            tries: 0,
            sittings: 0,
            why: None,
            wait_run: None,
            wake_at: None,
            began_at: None,
        }
    }

    fn job(step: i32) -> Job {
        Job {
            id: "0".repeat(32),
            agent: "a".into(),
            chat: None,
            request: "Find three places for Mom's birthday dinner,\nand put the one I pick on the calendar.".into(),
            state: "running".into(),
            step,
            sittings: 3,
            taken_run: None,
            recipe: None,
            ended_why: String::new(),
            made_at: 0,
            moved_at: 0,
            ended_at: None,
        }
    }

    fn held(id: i64, tool: &str, args: &str, held: &str) -> Call {
        Call {
            id,
            run: 1,
            tool: tool.into(),
            reads: true,
            counts: true,
            label: "none".into(),
            result: format!("h{id}"),
            held: Some(held.into()),
            args: Some(args.into()),
        }
    }

    #[test]
    fn the_page_is_the_plan_with_its_marks_the_notes_and_what_the_record_holds() {
        // FR-019, "The job page".
        let mut steps = vec![
            step(1, Kind::Find, "Places for dinner"),
            step(2, Kind::Find, "Tables on Saturday"),
            step(3, Kind::Ask, "Which place"),
            step(4, Kind::Do, "Put it on the calendar"),
            step(5, Kind::Final, "Final Review"),
        ];
        steps[0].state = "proven".into();
        steps[0].proof = Some(Proof::Find {
            new: 1,
            before: 0,
            empty: 0,
        });
        steps[0].note = "Nona's, Harbor Room and Alto all take groups of 8.".into();
        steps[1].state = "skipped".into();
        steps[2].state = "proven".into();
        steps[2].proof = Some(Proof::Ask);
        steps[2].note = "Nona's".into();
        steps[3].tool = Some("google_calendar_add".into());
        steps[3].tries = 1;
        steps[3].why = Some(Why::NotMade);
        let calls = [
            held(
                1,
                "places_nearby",
                r#"{"near":"home"}"#,
                "Nona's, Harbor Room, Alto",
            ),
            held(
                2,
                "browser_read",
                r#"{"url":"https://nonas.example/tables"}"#,
                "Saturday,\n8 people: 6:30 PM",
            ),
        ];
        let p = page(&job(4), &steps, &calls, 40, 10);
        assert_eq!(
            p,
            "# Job\n\
Request: Find three places for Mom's birthday dinner, and put the one I pick on the calendar.\n\
\n\
1. [x] find  Places for dinner (proof: 1 read brought back something new)\n\
2. [-] find  Tables on Saturday (skipped by the person)\n\
3. [x] ask   Which place (proof: the person answered)\n\
4. [ ] do    Put it on the calendar (google_calendar_add)    <- do this step only\n\
5. [ ] Final Review\n\
\n\
Step 4: What it is for.\n\
When the change is made, say in your reply what shows it: an order or confirmation number, or whether a payment went through. If the page offers a receipt to download, download it.\n\
The last try did not count: the step's tool did not make its change.\n\
\n\
Notes\n\
- Step 1: Nona's, Harbor Room and Alto all take groups of 8.\n\
- Step 3: The person answered: Nona's\n\
\n\
Results the record already holds\n\
- places_nearby {\"near\":\"home\"} -> Nona's, Harbor Room, Alto\n\
- browser_read {\"url\":\"https://nonas.example/tables\"} -> Saturday, 8 people: 6:30 PM\n\
\n\
Do step 4 only. You have 10 calls.\n"
        );
        // Only the newest results are shown, and a long one is cut.
        let many: Vec<Call> = (1..=7)
            .map(|i| held(i, "web_search", "{}", &"r".repeat(300)))
            .collect();
        let p = page(&job(4), &steps, &many, 5, 10);
        assert_eq!(p.matches("- web_search {} -> ").count(), 5);
        assert!(p.contains(&format!("{}…", "r".repeat(200))));
        assert!(!p.contains(&"r".repeat(201)));
    }

    #[test]
    fn final_reviews_page_says_it_has_no_tools_and_a_stuck_step_is_marked() {
        // FR-027, "The job page".
        let mut steps = vec![
            step(1, Kind::Find, "Look"),
            step(2, Kind::Final, "Final Review"),
        ];
        steps[0].state = "proven".into();
        steps[0].proof = Some(Proof::Find {
            new: 2,
            before: 1,
            empty: 0,
        });
        let p = page(&job(2), &steps, &[], 40, 10);
        assert!(
            p.ends_with("\nFinal Review has no tools. Write the result.\n"),
            "{p}"
        );
        assert!(!p.contains("<- do this step only"));
        let mut j = job(1);
        j.state = "stuck".into();
        steps[0].state = "stuck".into();
        steps[0].proof = None;
        let p = page(&j, &steps, &[], 40, 10);
        assert!(p.contains("1. [!] find  Look\n"), "{p}");
        assert!(!p.contains("Do step"), "{p}");
    }
}
