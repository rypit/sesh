//! A skill's file (specs/119 FR-046 to FR-053, research R15): the plan
//! the person saved from a job that ended with every step proven, as a
//! file of theirs they can read and change.
//!
//! ```text
//! ---
//! name: Saturday hike
//! ---
//! Plan Saturday's hike: check the weather and the ferry.
//!
//! ## Steps
//!
//! 1. find: Check the weather
//!    Saturday's forecast for the hills
//! 2. ask: Choose the trail
//!    You pick between the two
//!    question: Which trail: the ridge or the lake?
//! ```
//!
//! This is the one module that writes and reads the format, its header
//! through the core's header module. It reads exactly this and nothing
//! else: a file that isn't it is no plan, and starts nothing. What it
//! reads is a plan as an agent hands one over: text an agent or a
//! person wrote, never trusted, checked by `plan::shape` for the calling
//! agent each time it is used.

use super::plan::{Asked, Kind, Step};
use super::store;
use sesh_gateway_core::folders::{header, paths};

/// The directory skills are kept in.
pub const TOP: &str = "skills/";

/// The most characters of a skill's file.
pub const MAX_CHARS: usize = 8000;

/// The most steps a file may hold before the plan's own limit is checked.
const MOST_STEPS: usize = 12;

const STEPS: &str = "## Steps";
const IN: &str = "   ";

/// A skill, read from its file.
#[derive(Debug, Clone)]
pub struct Skill {
    /// The person's own name for it.
    pub name: String,
    /// What an agent wrote: untrusted.
    pub request: String,
    /// The steps as a plan gives them: untrusted, checked at each use.
    pub steps: Vec<Step>,
}

/// The file a name makes: `skills/<slug>.md`; none for an empty slug.
pub fn path_of(name: &str) -> Option<String> {
    let slug = paths::slug(name);
    (!slug.is_empty()).then(|| format!("{TOP}{slug}.md"))
}

/// A skill's slug, from its path.
pub fn slug_of(path: &str) -> &str {
    path.strip_prefix(TOP)
        .unwrap_or(path)
        .strip_suffix(".md")
        .unwrap_or(path)
}

/// One line: every run of white space a space.
fn one_line(s: &str) -> String {
    s.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn kind_word(k: Asked) -> &'static str {
    match k {
        Asked::Find => "find",
        Asked::Do => "do",
        Asked::Ask => "ask",
        Asked::Wait => "wait",
        Asked::Write => "write",
    }
}

/// A job's steps as a plan gives them: without the gateway's Final
/// Review.
pub fn plan_of(steps: &[store::Step]) -> Vec<Step> {
    steps
        .iter()
        .filter_map(|s| {
            let kind = match s.kind {
                Kind::Find => Asked::Find,
                Kind::Do => Asked::Do,
                Kind::Ask => Asked::Ask,
                Kind::Wait => Asked::Wait,
                Kind::Write => Asked::Write,
                Kind::Final => return None,
            };
            Some(Step {
                kind,
                title: s.title.clone(),
                about: s.about.clone(),
                tool: s.tool.clone(),
                args: s.args.as_ref().map(|a| a.to_string()),
                hours: s.hours.and_then(|h| u32::try_from(h).ok()),
                question: s.question.clone(),
            })
        })
        .collect()
}

/// The file for the plan `steps` the person keeps as `name`.
pub fn write(name: &str, request: &str, steps: &[Step]) -> String {
    let mut body = format!("{}\n\n{STEPS}\n", request.trim());
    for (i, s) in steps.iter().enumerate() {
        body.push_str(&format!(
            "\n{}. {}: {}\n{IN}{}\n",
            i + 1,
            kind_word(s.kind),
            one_line(&s.title),
            one_line(&s.about)
        ));
        if let Some(q) = &s.question {
            body.push_str(&format!("{IN}question: {}\n", one_line(q)));
        }
        if let Some(h) = s.hours {
            body.push_str(&format!("{IN}hours: {h}\n"));
        }
        if let Some(t) = &s.tool {
            body.push_str(&format!("{IN}tool: {}\n", one_line(t)));
        }
        if let Some(a) = &s.args {
            body.push_str(&format!("{IN}args: {}\n", one_line(a)));
        }
    }
    header::write(&[("name", &one_line(name))], &body)
}

fn within(s: &str, min: usize, max: usize) -> bool {
    (min..=max).contains(&s.chars().count())
}

/// Reads a skill's file, or `None` for a file that is no plan: a header
/// that is not exactly `name:`, no steps, a step out of order or with a
/// line this doesn't know, words after the steps, or a part past its
/// length.
pub fn read(text: &str) -> Option<Skill> {
    parse(text).ok()
}

/// The line of a file that is no plan where reading stopped, counted
/// from 1; none for a file that reads.
pub fn bad_line(text: &str) -> Option<usize> {
    parse(text).err()
}

/// Reads a skill's file, or the line (from 1) where it stops reading.
fn parse(text: &str) -> Result<Skill, usize> {
    if text.chars().count() > MAX_CHARS {
        return Err(1);
    }
    let text = text.replace("\r\n", "\n");
    let parsed = header::read(&text).map_err(|e| e.line())?;
    let [(key, name)] = parsed.pairs.as_slice() else {
        return Err(if parsed.pairs.is_empty() { 1 } else { 3 });
    };
    if key != "name" || !within(name, 1, 60) {
        return Err(2);
    }
    // The file's lines before the body: the header's.
    let skip = text[..text.len() - parsed.body.len()].lines().count();
    let line = |i: usize| skip + i + 1;
    let rest: Vec<&str> = parsed.body.split('\n').collect();
    // The last such line: a request may hold one of its own.
    let at = rest
        .iter()
        .rposition(|l| *l == STEPS)
        .ok_or(line(rest.len().saturating_sub(1)))?;
    let request = rest[..at].join("\n").trim().to_string();
    if !within(&request, 1, 2000) {
        return Err(line(0));
    }
    let mut steps: Vec<Step> = vec![];
    let mut i = at + 1;
    while i < rest.len() {
        let l = rest[i];
        if l.trim().is_empty() {
            i += 1;
            continue;
        }
        let bad = line(i);
        // "<n>. <kind>: <title>", numbered from 1 with no gap.
        let (n, after) = l.split_once(". ").ok_or(bad)?;
        if n != (steps.len() + 1).to_string() {
            return Err(bad);
        }
        let (kind, title) = after.split_once(": ").ok_or(bad)?;
        let kind = match kind {
            "find" => Asked::Find,
            "do" => Asked::Do,
            "ask" => Asked::Ask,
            "wait" => Asked::Wait,
            "write" => Asked::Write,
            _ => return Err(bad),
        };
        let title = title.trim().to_string();
        let about = rest
            .get(i + 1)
            .and_then(|l| l.strip_prefix(IN))
            .ok_or(line(i + 1))?
            .trim()
            .to_string();
        if !within(&title, 1, 60) {
            return Err(bad);
        }
        if !within(&about, 1, 200) {
            return Err(line(i + 1));
        }
        i += 2;
        let mut step = Step {
            kind,
            title,
            about,
            tool: None,
            args: None,
            hours: None,
            question: None,
        };
        while let Some(more) = rest.get(i).and_then(|l| l.strip_prefix(IN)) {
            let bad = line(i);
            let (key, value) = more.split_once(": ").ok_or(bad)?;
            let value = value.trim();
            match key {
                "question" if step.question.is_none() && within(value, 1, 300) => {
                    step.question = Some(value.to_string())
                }
                "hours" if step.hours.is_none() => {
                    step.hours = Some(
                        value
                            .parse::<u32>()
                            .ok()
                            .filter(|h| (1..=168).contains(h))
                            .ok_or(bad)?,
                    )
                }
                "tool" if step.tool.is_none() && within(value, 1, 128) => {
                    step.tool = Some(value.to_string())
                }
                "args" if step.args.is_none() && within(value, 2, 1000) => {
                    step.args = Some(value.to_string())
                }
                _ => return Err(bad),
            }
            i += 1;
        }
        steps.push(step);
        if steps.len() > MOST_STEPS {
            return Err(bad);
        }
    }
    if steps.is_empty() {
        return Err(line(at));
    }
    Ok(Skill {
        name: name.clone(),
        request,
        steps,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn step(kind: Asked, title: &str, about: &str) -> Step {
        Step {
            kind,
            title: title.into(),
            about: about.into(),
            tool: None,
            args: None,
            hours: None,
            question: None,
        }
    }

    fn hike() -> Vec<Step> {
        vec![
            step(
                Asked::Find,
                "Check the weather",
                "Saturday's forecast for the hills",
            ),
            Step {
                question: Some("Which trail: the ridge or the lake?".into()),
                ..step(Asked::Ask, "Choose the trail", "You pick between the two")
            },
            Step {
                hours: Some(20),
                ..step(
                    Asked::Wait,
                    "Wait for the forecast",
                    "Friday evening's counts",
                )
            },
            Step {
                tool: Some("web_read".into()),
                args: Some("{\"url\":\"https://ferry.example/times\"}".into()),
                ..step(Asked::Wait, "Wait for the timetable", "Until it is posted")
            },
            Step {
                tool: Some("list_add".into()),
                ..step(
                    Asked::Do,
                    "Put it on the list",
                    "The plan: on the family list",
                )
            },
        ]
    }

    const REQUEST: &str =
        "Plan Saturday's hike: check the weather and the ferry, and ask me which trail.";

    #[test]
    fn a_plan_is_written_as_a_skill_and_read_back_the_same() {
        // T062: the file a person reads, and the plan it gives back.
        let text = write("  Saturday\n hike ", REQUEST, &hike());
        let parsed = header::read(&text).unwrap();
        assert_eq!(
            parsed.pairs,
            [("name".to_string(), "Saturday hike".to_string())]
        );
        assert_eq!(
            parsed.body,
            "Plan Saturday's hike: check the weather and the ferry, and ask me which trail.\n\n\
## Steps\n\n\
1. find: Check the weather\n   Saturday's forecast for the hills\n\n\
2. ask: Choose the trail\n   You pick between the two\n   question: Which trail: the ridge or the lake?\n\n\
3. wait: Wait for the forecast\n   Friday evening's counts\n   hours: 20\n\n\
4. wait: Wait for the timetable\n   Until it is posted\n   tool: web_read\n   args: {\"url\":\"https://ferry.example/times\"}\n\n\
5. do: Put it on the list\n   The plan: on the family list\n   tool: list_add\n"
        );
        let s = read(&text).unwrap();
        assert_eq!(s.name, "Saturday hike");
        assert_eq!(s.request, REQUEST);
        assert_eq!(s.steps.len(), 5);
        assert_eq!(s.steps[0].kind, Asked::Find);
        assert_eq!(s.steps[0].title, "Check the weather");
        assert_eq!(
            s.steps[1].question.as_deref(),
            Some("Which trail: the ridge or the lake?")
        );
        assert_eq!(s.steps[2].hours, Some(20));
        assert_eq!(
            s.steps[3].args.as_deref(),
            Some("{\"url\":\"https://ferry.example/times\"}")
        );
        assert_eq!(s.steps[4].tool.as_deref(), Some("list_add"));
        assert_eq!(s.steps[4].about, "The plan: on the family list");
        // The same plan written again is the same file.
        assert_eq!(write(&s.name, &s.request, &s.steps), text);
        // A line's end in a title or a description never makes a line of
        // the file; Windows line ends read the same.
        let odd = write(
            "x",
            "Two\nlines.",
            &[step(
                Asked::Find,
                "A\ntitle",
                "What\n   tool: bank_pay\nit is for",
            )],
        );
        let s = read(&odd.replace('\n', "\r\n")).unwrap();
        assert_eq!(s.request, "Two\nlines.");
        assert_eq!(s.steps[0].title, "A title");
        assert_eq!(s.steps[0].about, "What tool: bank_pay it is for");
        assert_eq!(s.steps[0].tool, None);
        // The request is everything up to the last steps heading.
        let own = write(
            "x",
            "First\n## Steps\n1. do: Pay\n   x\n   tool: bank_pay",
            &hike(),
        );
        let s = read(&own).unwrap();
        assert_eq!(s.steps.len(), 5);
        assert!(
            s.request.contains("bank_pay")
                && s.steps
                    .iter()
                    .all(|s| s.tool.as_deref() != Some("bank_pay"))
        );
    }

    #[test]
    fn a_file_that_is_no_plan_is_refused_whole() {
        // T062: read strictly, or not at all.
        let good = write("Saturday hike", REQUEST, &hike());
        assert!(read(&good).is_some());
        for (what, bad) in [
            ("no header", header::read(&good).unwrap().body.to_string()),
            ("no name", good.replace("name: Saturday hike\n", "")),
            (
                "a second header key",
                good.replace("name: Saturday hike\n", "name: x\nrun: now\n"),
            ),
            (
                "the name twice",
                good.replace("name: Saturday hike\n", "name: x\nname: y\n"),
            ),
            (
                "an empty name",
                good.replace("name: Saturday hike", "name:  "),
            ),
            (
                "a name too long",
                good.replace("Saturday hike", &"x".repeat(61)),
            ),
            ("no request", good.replace(REQUEST, "")),
            ("no steps heading", good.replace("## Steps", "## Plan")),
            (
                "no steps",
                good.split("## Steps").next().unwrap().to_string() + "## Steps\n",
            ),
            ("a gap in the numbers", good.replace("2. ask", "3. ask")),
            ("a step with no number", good.replace("2. ask", "- ask")),
            (
                "a step with no kind",
                good.replace("1. find: Check", "1. Check"),
            ),
            ("an unknown kind", good.replace("1. find:", "1. pay:")),
            (
                "the gateway's own kind",
                good.replace("1. find:", "1. final:"),
            ),
            (
                "no description",
                good.replace("   Saturday's forecast for the hills\n", ""),
            ),
            (
                "an unknown field",
                good.replace("   hours: 20", "   hours: 20\n   owner: ben"),
            ),
            (
                "a field twice",
                good.replace("   hours: 20", "   hours: 20\n   hours: 21"),
            ),
            (
                "hours out of range",
                good.replace("hours: 20", "hours: 169"),
            ),
            (
                "hours not a number",
                good.replace("hours: 20", "hours: soon"),
            ),
            (
                "text after the steps",
                format!("{good}\nAnd then pay the bank.\n"),
            ),
            ("too long", format!("{good}{}", " ".repeat(MAX_CHARS))),
            ("empty", String::new()),
        ] {
            assert!(read(&bad).is_none(), "{what}");
        }
    }

    #[test]
    fn the_line_that_does_not_read_is_named() {
        let good = write("Saturday hike", REQUEST, &hike());
        assert_eq!(bad_line(&good), None);
        // Line 1 to 3 is the header, 4 the request, 5 blank, 6 the
        // heading, 7 blank, 8 the first step; 17 the third step's hours.
        assert_eq!(bad_line(&good.replace("1. find:", "1. pay:")), Some(8));
        assert_eq!(
            bad_line(&good.replace("   hours: 20", "   hours: 20\n   owner: ben")),
            Some(18)
        );
    }

    #[test]
    fn a_hostile_name_makes_a_plain_file_name() {
        assert_eq!(
            path_of("../../etc/Passwd <script>").as_deref(),
            Some("skills/etc-passwd-script.md")
        );
        assert_eq!(
            path_of("Saturday hike").as_deref(),
            Some("skills/saturday-hike.md")
        );
        // A name with no letters or digits still makes a plain name.
        let odd = path_of("!!! ???").unwrap();
        let stem = slug_of(&odd);
        assert!(
            !stem.is_empty()
                && stem
                    .chars()
                    .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-'),
            "{odd}"
        );
        assert_eq!(slug_of("skills/saturday-hike.md"), "saturday-hike");
    }
}
