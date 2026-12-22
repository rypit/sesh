//! A schedule's file (specs/108 FR-042, FR-048, research R13;
//! contracts/folder.md): what runs and when, in the person's
//! `schedules/` folder.
//!
//! ```text
//! ---
//! name: Weekend market list
//! when: Fri 07:30
//! tz: Europe/Oslo
//! ---
//! Look at the farmers' market page and tell me which stalls are there.
//! ```
//!
//! `when` is a systemd calendar line in the zone `tz` names. With
//! `watch: <a public page's address>` each of its times is a look at the
//! page; with `run: skill <name>` the time begins that skill and there is
//! no body. This is the one module that writes and reads the format:
//! plain `key: value` lines, each key once, and nothing else. A file that
//! isn't that doesn't parse, and a schedule whose file doesn't parse
//! never fires.
//!
//! What stays in the schedule's row is the person's own choices on cards
//! and the firing state. The body was written by an agent: it reaches
//! each run as untrusted content, never as an instruction.

use super::when::When;
use jiff::tz::TimeZone;

/// The top folder schedules are kept in.
pub const TOP: &str = "schedules";

const OPEN: &str = "---";
const SKILL: &str = "skill ";

/// A schedule's definition, read from its file.
#[derive(Debug, Clone)]
pub struct Def {
    /// The person's name for it.
    pub name: String,
    pub when: When,
    /// `when` as the file writes it.
    pub line: String,
    pub tz: TimeZone,
    /// The zone's name, as the file writes it.
    pub zone: String,
    /// The public page it looks at on each of its times.
    pub watch: Option<String>,
    /// The file name of the skill it begins each time.
    pub skill: Option<String>,
    /// What its agent is asked each time; empty with a skill.
    pub request: String,
}

impl Def {
    /// Up to `n` of its times strictly after `from`.
    pub fn upcoming(&self, from: i64, n: usize) -> Vec<i64> {
        self.when.upcoming(from, &self.tz, n)
    }

    /// Its first time strictly after `from`, if it has one.
    pub fn next_after(&self, from: i64) -> Option<i64> {
        self.when.next_after(from, &self.tz)
    }
}

/// A schedule's path under [`TOP`], from its file name.
pub fn path(slug: &str) -> String {
    format!("{slug}.md")
}

/// The file name a name makes.
pub fn slug(name: &str) -> String {
    crate::core::folders::paths::slug(name)
}

/// One line: every run of white space a space.
fn one_line(s: &str) -> String {
    s.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// The parts of a schedule, as its file is written from them.
pub struct Parts<'a> {
    pub name: &'a str,
    pub when: &'a str,
    pub zone: &'a str,
    pub watch: Option<&'a str>,
    /// The skill's file name.
    pub skill: Option<&'a str>,
    pub request: &'a str,
}

/// The file for a schedule of these parts.
pub fn write(p: &Parts<'_>) -> String {
    let mut out = format!(
        "{OPEN}\nname: {}\nwhen: {}\ntz: {}\n",
        one_line(p.name),
        one_line(p.when),
        one_line(p.zone)
    );
    if let Some(w) = p.watch {
        out.push_str(&format!("watch: {}\n", one_line(w)));
    }
    if let Some(s) = p.skill {
        out.push_str(&format!("run: {SKILL}{}\n", one_line(s)));
    }
    out.push_str(OPEN);
    out.push('\n');
    let body = p.request.trim();
    if !body.is_empty() {
        out.push_str(body);
        out.push('\n');
    }
    out
}

fn within(s: &str, min: usize, max: usize) -> bool {
    (min..=max).contains(&s.chars().count())
}

/// Whether `url` reads as a plain http(s) address with a host and no
/// login. (Whether it is on the public internet is checked when it is
/// written and at every look.)
fn plain_address(url: &str) -> bool {
    url::Url::parse(url).is_ok_and(|u| {
        matches!(u.scheme(), "http" | "https")
            && u.host_str().is_some()
            && u.username().is_empty()
            && u.password().is_none()
    })
}

/// Reads a schedule's file, or `None` for one that doesn't parse: no
/// front matter, a key this doesn't know or has twice, no `name`, `when`
/// or `tz`, a `when` that is no calendar line, a zone nobody knows, both
/// a skill and a request, or neither.
pub fn read(text: &str) -> Option<Def> {
    let text = text.replace("\r\n", "\n");
    let mut lines = text.split('\n');
    if lines.next()? != OPEN {
        return None;
    }
    let (mut name, mut line, mut zone, mut watch, mut run) = (None, None, None, None, None);
    loop {
        let l = lines.next()?;
        if l == OPEN {
            break;
        }
        let (key, value) = l.split_once(": ")?;
        let value = value.trim().to_string();
        let slot = match key {
            "name" => &mut name,
            "when" => &mut line,
            "tz" => &mut zone,
            "watch" => &mut watch,
            "run" => &mut run,
            _ => return None,
        };
        if slot.is_some() || value.is_empty() {
            return None;
        }
        *slot = Some(value);
    }
    let (name, line, zone) = (name?, line?, zone?);
    if !within(&name, 1, 60) || !within(&zone, 1, 64) {
        return None;
    }
    let when = When::parse(&line).ok()?;
    let tz = TimeZone::get(&zone).ok()?;
    if watch
        .as_deref()
        .is_some_and(|w| !within(w, 1, 2000) || !plain_address(w))
    {
        return None;
    }
    let skill = match run {
        None => None,
        Some(r) => {
            let s = r.strip_prefix(SKILL)?.trim();
            if s.is_empty() || slug(s) != s {
                return None;
            }
            Some(s.to_string())
        }
    };
    let request = lines.collect::<Vec<_>>().join("\n").trim().to_string();
    // What it does is words or a skill: one of the two.
    if skill.is_some() != request.is_empty() || !within(&request, 0, 2000) {
        return None;
    }
    Some(Def {
        name,
        when,
        line,
        tz,
        zone,
        watch,
        skill,
        request,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn market() -> Parts<'static> {
        Parts {
            name: "Weekend market list",
            when: "Fri 07:30",
            zone: "Europe/Oslo",
            watch: None,
            skill: None,
            request: "Look at the farmers' market page.\nTell me which stalls are there.",
        }
    }

    #[test]
    fn a_schedule_is_written_as_a_file_and_read_back_the_same() {
        // T070b, FR-042, FR-048 (contracts/folder.md).
        let text = write(&market());
        assert_eq!(
            text,
            "---\nname: Weekend market list\nwhen: Fri 07:30\ntz: Europe/Oslo\n---\n\
Look at the farmers' market page.\nTell me which stalls are there.\n"
        );
        let d = read(&text).unwrap();
        assert_eq!(d.name, "Weekend market list");
        assert_eq!(d.line, "Fri 07:30");
        assert_eq!(d.when.words(), "Every Friday at 07:30");
        assert_eq!(d.zone, "Europe/Oslo");
        assert_eq!((d.watch, d.skill), (None, None));
        assert_eq!(
            d.request,
            "Look at the farmers' market page.\nTell me which stalls are there."
        );
        // A watched page, looked at on its times.
        let text = write(&Parts {
            when: "*:0/30",
            watch: Some("https://town-pool.example/hours"),
            ..market()
        });
        let d = read(&text).unwrap();
        assert_eq!(d.watch.as_deref(), Some("https://town-pool.example/hours"));
        assert_eq!(d.when.words(), "Every 30 minutes");
        // A skill, and no body.
        let text = write(&Parts {
            skill: Some("saturday-hike"),
            request: "",
            ..market()
        });
        assert!(text.ends_with("run: skill saturday-hike\n---\n"), "{text}");
        let d = read(&text).unwrap();
        assert_eq!(d.skill.as_deref(), Some("saturday-hike"));
        assert_eq!(d.request, "");
        // A line's end in a name never makes a line of the file, and
        // Windows line ends read the same.
        let text = write(&Parts {
            name: "Market\nwatch: http://evil.example",
            ..market()
        });
        let d = read(&text.replace('\n', "\r\n")).unwrap();
        assert_eq!(d.name, "Market watch: http://evil.example");
        assert_eq!(d.watch, None);
        // A request may hold a line of dashes of its own: the front
        // matter ends at the first.
        let d = read(&write(&Parts {
            request: "First.\n---\nwhen: minutely",
            ..market()
        }))
        .unwrap();
        assert_eq!(d.request, "First.\n---\nwhen: minutely");
        assert_eq!(d.line, "Fri 07:30");
        // Its times are in its own zone: 07:30 in Oslo, winter and summer.
        let oslo = |t: i64| {
            jiff::Timestamp::from_second(t)
                .unwrap()
                .to_zoned_datetime(d.tz.clone())
                .strftime("%a %H:%M %z")
                .to_string()
        };
        let winter = d.upcoming(1_797_958_800, 1);
        assert_eq!(oslo(winter[0]), "Fri 07:30 +0100");
        let summer = d.next_after(1_782_000_000).unwrap();
        assert_eq!(oslo(summer), "Fri 07:30 +0200");
    }

    #[test]
    fn a_file_outside_the_shape_doesnt_parse() {
        // T070b, FR-048: read strictly, or not at all.
        let good = write(&market());
        assert!(read(&good).is_some());
        let skill = write(&Parts {
            skill: Some("saturday-hike"),
            request: "",
            ..market()
        });
        assert!(read(&skill).is_some());
        for (what, bad) in [
            ("no front matter", good.replacen("---\n", "", 1)),
            ("front matter never closed", good.replace("\n---\n", "\n")),
            ("an unknown key", good.replace("tz:", "post: main\ntz:")),
            ("a key twice", good.replace("tz:", "when: daily\ntz:")),
            ("no name", good.replace("name: Weekend market list\n", "")),
            ("no when", good.replace("when: Fri 07:30\n", "")),
            ("no tz", good.replace("tz: Europe/Oslo\n", "")),
            ("an empty value", good.replace("Europe/Oslo", " ")),
            (
                "a when that is no line",
                good.replace("Fri 07:30", "every Friday"),
            ),
            (
                "a when with its own zone",
                good.replace("Fri 07:30", "Fri 07:30 UTC"),
            ),
            (
                "an unknown zone",
                good.replace("Europe/Oslo", "Europe/Lauvik"),
            ),
            (
                "a name too long",
                good.replace("Weekend market list", &"x".repeat(61)),
            ),
            (
                "a watch that is no address",
                good.replace("tz:", "watch: the pool page\ntz:"),
            ),
            (
                "a watch with a login",
                good.replace("tz:", "watch: https://me:pw@pool.example/\ntz:"),
            ),
            (
                "a watch of a file",
                good.replace("tz:", "watch: file:///etc/passwd\ntz:"),
            ),
            (
                "no request and no skill",
                good.split("---\n")
                    .take(2)
                    .collect::<Vec<_>>()
                    .join("---\n")
                    + "---\n",
            ),
            ("a request too long", format!("{good}{}", "x".repeat(2001))),
            (
                "a skill and a request",
                format!("{skill}Post only if a deal passes.\n"),
            ),
            (
                "a run that is no skill",
                skill.replace("run: skill saturday-hike", "run: rm -rf"),
            ),
            (
                "a skill that is no file name",
                skill.replace("saturday-hike", "../memory/profile"),
            ),
            ("empty", String::new()),
        ] {
            assert!(read(&bad).is_none(), "{what}");
        }
    }
}
