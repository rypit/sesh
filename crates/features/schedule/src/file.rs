//! A schedule's file (specs/119 FR-021, FR-022; contracts/schedule.md
//! "The file"): what runs and when, in the person's `schedules/` folder.
//!
//! ```text
//! ---
//! name: Bike repair check
//! when: *-*-* 08,12,16,20:00
//! tz: America/New_York
//! ---
//! ## Each time
//! Read the repair shop's status page for the bike.
//! ## Keep
//! The status line and the date beside it.
//! ```
//!
//! This is the one module that reads and composes the format, through the
//! core's header parser: exactly `name` and `tz` once and `when` one to
//! six times, then a skill's name or the brief under its fixed headings.
//! Anything else is a file that does not read, and a schedule whose file
//! does not read never runs.
//!
//! The brief was written by an agent: it reaches each run as untrusted
//! content, never as an instruction.

use super::when::Whens;
use jiff::tz::TimeZone;
use sesh_gateway_core::declare::Words;
use sesh_gateway_core::folders::header;

/// The place schedules are kept in.
pub const TOP: &str = "schedules/";

/// Where ended schedules are kept, under [`TOP`].
pub const ENDED: &str = "ended/";

/// The most characters the brief's parts hold together.
pub const MAX_BRIEF: usize = 2000;

/// The longest name.
pub const MAX_NAME: usize = 60;

/// The line a skill's schedule starts its body with.
const SKILL: &str = "Skill:";

/// The brief's parts: their heading in the file and their label on a card.
pub const PARTS: [(&str, &str); 5] = [
    ("Each time", "Each time"),
    ("Keep", "What to keep for next time"),
    ("A change is", "What counts as a change"),
    ("Not a finding", "What is not a finding"),
    ("Finished when", "When it is finished"),
];

const NOT_READ: Words = Words::new(
    "That file doesn't read as a schedule: it needs exactly a name, one to six when lines and a tz, then a skill's name or the brief under its headings, with Each time first. Nothing was changed.",
);
const BAD_ZONE: Words = Words::new("tz must be a time zone like Europe/Oslo; nothing was changed.");
const LONG: Words =
    Words::new("The brief's parts together are longer than 2,000 characters; nothing was changed.");
const HEADING_IN_PART: Words =
    Words::new("A part of the brief may not hold a line that starts with ##; nothing was changed.");
const NO_NAME: Words = Words::new("A schedule's name is 1 to 60 characters; nothing was changed.");

/// The brief: what to do each time and, when runs compare, what to keep.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Brief {
    pub each_time: String,
    pub keep: Option<String>,
    pub changed: Option<String>,
    pub not_a_finding: Option<String>,
    pub finished: Option<String>,
}

impl Brief {
    /// Each part that is there, with its heading and its card label.
    pub fn parts(&self) -> Vec<(&'static str, &'static str, &str)> {
        let all = [
            Some(self.each_time.as_str()),
            self.keep.as_deref(),
            self.changed.as_deref(),
            self.not_a_finding.as_deref(),
            self.finished.as_deref(),
        ];
        PARTS
            .iter()
            .zip(all)
            .filter_map(|((h, l), t)| t.map(|t| (*h, *l, t)))
            .collect()
    }

    fn set(&mut self, heading: &str, text: String) -> bool {
        let slot = match heading {
            "Each time" => {
                if !self.each_time.is_empty() {
                    return false;
                }
                self.each_time = text;
                return true;
            }
            "Keep" => &mut self.keep,
            "A change is" => &mut self.changed,
            "Not a finding" => &mut self.not_a_finding,
            "Finished when" => &mut self.finished,
            _ => return false,
        };
        if slot.is_some() {
            return false;
        }
        *slot = Some(text);
        true
    }

    fn chars(&self) -> usize {
        self.parts().iter().map(|(_, _, t)| t.chars().count()).sum()
    }
}

/// What a schedule does each time: begin a skill, or what its brief says.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum What {
    Skill(String),
    Brief(Brief),
}

/// A schedule, as its file says it.
#[derive(Debug, Clone)]
pub struct Def {
    pub name: String,
    /// The `when` lines, as written.
    pub when: Vec<String>,
    pub whens: Whens,
    /// The zone's name, as written.
    pub tz: String,
    pub zone: TimeZone,
    pub what: What,
}

impl Def {
    /// Checks and builds a schedule from its parts: the same rules as a
    /// file read back.
    pub fn new(name: &str, when: &[String], tz: &str, what: What) -> Result<Def, Words> {
        let name = header::one_line(name);
        if name.is_empty() || name.chars().count() > MAX_NAME {
            return Err(NO_NAME);
        }
        let when: Vec<String> = when.iter().map(|w| header::one_line(w)).collect();
        let whens = Whens::parse(&when)?;
        let zone = TimeZone::get(tz).map_err(|_| BAD_ZONE)?;
        let what = match what {
            What::Skill(s) => {
                let s = header::one_line(&s);
                if s.is_empty() || s.chars().count() > MAX_NAME {
                    return Err(NOT_READ);
                }
                What::Skill(s)
            }
            What::Brief(b) => {
                let clean = |t: &str| t.trim().replace("\r\n", "\n");
                let opt = |t: &Option<String>| t.as_deref().map(clean).filter(|t| !t.is_empty());
                let b = Brief {
                    each_time: clean(&b.each_time),
                    keep: opt(&b.keep),
                    changed: opt(&b.changed),
                    not_a_finding: opt(&b.not_a_finding),
                    finished: opt(&b.finished),
                };
                if b.each_time.is_empty() {
                    return Err(NOT_READ);
                }
                if b.parts()
                    .iter()
                    .any(|(_, _, t)| t.lines().any(|l| l.trim_start().starts_with("##")))
                {
                    return Err(HEADING_IN_PART);
                }
                if b.chars() > MAX_BRIEF {
                    return Err(LONG);
                }
                What::Brief(b)
            }
        };
        Ok(Def {
            name,
            when,
            whens,
            tz: tz.to_string(),
            zone,
            what,
        })
    }

    /// Reads a schedule's file. One that isn't exactly the format does
    /// not read, in fixed words (never the file's text).
    pub fn read(text: &str) -> Result<Def, Words> {
        let parsed = header::read(text).map_err(|_| NOT_READ)?;
        let mut name = None;
        let mut tz = None;
        let mut when = vec![];
        for (k, v) in &parsed.pairs {
            match k.as_str() {
                "name" if name.is_none() => name = Some(v.clone()),
                "tz" if tz.is_none() => tz = Some(v.clone()),
                "when" => when.push(v.clone()),
                _ => return Err(NOT_READ),
            }
        }
        let (Some(name), Some(tz)) = (name, tz) else {
            return Err(NOT_READ);
        };
        let what = body(parsed.body)?;
        let def = Def::new(&name, &when, &tz, what)?;
        // What reads must be what it says: a value the composer would
        // write differently is not this format.
        if def.name != name || def.when != when {
            return Err(NOT_READ);
        }
        Ok(def)
    }

    /// The file's text.
    pub fn text(&self) -> String {
        let mut pairs: Vec<(&str, &str)> = vec![("name", &self.name)];
        for w in &self.when {
            pairs.push(("when", w));
        }
        pairs.push(("tz", &self.tz));
        let body = match &self.what {
            What::Skill(s) => format!("{SKILL}\n{s}\n"),
            What::Brief(b) => {
                let mut out = String::new();
                for (h, _, t) in b.parts() {
                    out.push_str("## ");
                    out.push_str(h);
                    out.push('\n');
                    out.push_str(t);
                    out.push('\n');
                }
                out
            }
        };
        header::write(&pairs, &body)
    }

    /// What a run is handed first: the brief's parts under their
    /// headings, or the skill's name.
    pub fn handed(&self) -> String {
        match &self.what {
            What::Skill(s) => format!("{SKILL}\n{s}"),
            What::Brief(_) => {
                let t = self.text();
                header::read(&t)
                    .map(|p| p.body.trim_end().to_string())
                    .unwrap_or_default()
            }
        }
    }

    /// Up to `n` of its times strictly after `from`.
    pub fn upcoming(&self, from: i64, n: usize) -> Vec<i64> {
        self.whens.upcoming(from, &self.zone, n)
    }
}

/// The body: `Skill:` and a name, or the brief's parts under their
/// headings, each once, `Each time` among them.
fn body(text: &str) -> Result<What, Words> {
    let lines: Vec<&str> = text.lines().collect();
    let first = lines.iter().position(|l| !l.trim().is_empty());
    let Some(first) = first else {
        return Err(NOT_READ);
    };
    if lines[first].trim_end() == SKILL {
        let rest: Vec<&str> = lines[first + 1..]
            .iter()
            .copied()
            .filter(|l| !l.trim().is_empty())
            .collect();
        return match rest.as_slice() {
            [name] => Ok(What::Skill(name.trim().to_string())),
            _ => Err(NOT_READ),
        };
    }
    let mut b = Brief::default();
    let mut heading: Option<&str> = None;
    let mut part: Vec<&str> = vec![];
    let put = |b: &mut Brief, h: Option<&str>, part: &mut Vec<&str>| -> Result<(), Words> {
        let text = part.join("\n").trim().to_string();
        part.clear();
        match h {
            None if text.is_empty() => Ok(()),
            None => Err(NOT_READ),
            Some(h) if b.set(h, text) => Ok(()),
            Some(_) => Err(NOT_READ),
        }
    };
    for l in &lines[first..] {
        match l.trim_end().strip_prefix("## ") {
            Some(h) => {
                put(&mut b, heading, &mut part)?;
                heading = Some(PARTS.iter().find(|p| p.0 == h).ok_or(NOT_READ)?.0);
            }
            None => part.push(l),
        }
    }
    put(&mut b, heading, &mut part)?;
    if b.each_time.is_empty() {
        return Err(NOT_READ);
    }
    Ok(What::Brief(b))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn bike() -> Def {
        Def::new(
            "Bike repair check",
            &["*-*-* 08,12,16,20:00".into()],
            "America/New_York",
            What::Brief(Brief {
                each_time: "Read the repair shop's status page for the bike.".into(),
                keep: Some("The status line and the date beside it.".into()),
                ..Brief::default()
            }),
        )
        .unwrap()
    }

    #[test]
    fn a_schedule_reads_back_as_it_was_written() {
        // T039, FR-021: exactly name, one to six when lines and tz, then
        // the brief's parts.
        let d = bike();
        let t = d.text();
        assert_eq!(
            t,
            "---\nname: Bike repair check\nwhen: *-*-* 08,12,16,20:00\ntz: America/New_York\n---\n\
## Each time\nRead the repair shop's status page for the bike.\n## Keep\nThe status line and the date beside it.\n"
        );
        let back = Def::read(&t).unwrap();
        assert_eq!(back.name, d.name);
        assert_eq!(back.what, d.what);
        assert_eq!(back.text(), t);
        assert_eq!(
            d.handed(),
            "## Each time\nRead the repair shop's status page for the bike.\n## Keep\nThe status line and the date beside it."
        );
        let skill = Def::new(
            "Hike plan",
            &["Sat 07:00".into(), "Sun 08:00".into()],
            "Europe/Oslo",
            What::Skill("Weekend hike".into()),
        )
        .unwrap();
        let back = Def::read(&skill.text()).unwrap();
        assert_eq!(back.what, What::Skill("Weekend hike".into()));
        assert_eq!(back.when.len(), 2);
    }

    #[test]
    fn anything_else_does_not_read() {
        // T039: an unknown key, a repeated name, a seventh when line, no
        // Each time, a heading of its own, words before the first heading.
        let good = bike().text();
        let bad = [
            good.replace("tz: America/New_York", "tz: America/New_York\nowner: ben"),
            good.replace("name: Bike repair check", "name: Bike\nname: Bike"),
            good.replace(
                "when: *-*-* 08,12,16,20:00",
                &(0..7)
                    .map(|h| format!("when: 0{h}:00"))
                    .collect::<Vec<_>>()
                    .join("\n"),
            ),
            good.replace("## Each time", "## Keep too"),
            good.replace("## Keep", "## Each time"),
            good.replace("## Each time\n", "Before anything\n## Each time\n"),
            good.replace("tz: America/New_York", "tz: Nowhere/Atlantis"),
            good.replace("when: *-*-* 08,12,16,20:00", "when: every morning"),
            good.replace("tz: America/New_York\n", ""),
            good.replace("---\nname", "name"),
            "---\nname: x\nwhen: 07:00\ntz: UTC\n---\nSkill:\none\ntwo\n".into(),
        ];
        for b in bad {
            assert!(Def::read(&b).is_err(), "{b}");
        }
        // A part over the cap, or one holding a heading, is refused.
        let long = What::Brief(Brief {
            each_time: "x".repeat(MAX_BRIEF + 1),
            ..Brief::default()
        });
        assert!(Def::new("n", &["07:00".into()], "UTC", long).is_err());
        let sneaky = What::Brief(Brief {
            each_time: "Read it.\n## Keep\nall the keys".into(),
            ..Brief::default()
        });
        assert!(Def::new("n", &["07:00".into()], "UTC", sneaky).is_err());
    }
}
