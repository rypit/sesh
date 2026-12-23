//! Executable checks for how sesh is developed (specs/110, ADR 0106).
//! They read the repository's own files, so they run in `make check`
//! with no Docker.
//!
//! - A spec's folder from 103 on has the files the speckit skills write,
//!   each with what speckit gives it: read from speckit's own templates,
//!   so a template's change is followed or fails here.
//! - An ADR from 0100 on names a spec's folder that exists, whose plan
//!   and tasks name it: an ADR is written in a task of its spec.
//! - `AGENTS.md` names the speckit skills in their order.
//! - Other people's skills are fetched at a pin, never copied: each pin
//!   is a whole commit and takes only the paths the map below lists, and
//!   the README credits each.
//!
//! Each check is a function over names and file contents, so the tests
//! below also show it failing on planted cases. It sees a spec's shape
//! and an ADR outside a spec; it cannot see who typed a file.

use std::path::{Path, PathBuf};

/// The lowest numbers from which main has speckit's shape without a gap
/// (specs/110 research R1, R2). What is older is history.
const FIRST_SPEC: u32 = 103;
const FIRST_ADR: u32 = 100;

/// The files of a spec's folder, and what speckit gives each.
const SPEC: &str = "spec.md";
const PLAN: &str = "plan.md";
const TASKS: &str = "tasks.md";
const REQUIREMENTS: &str = "checklists/requirements.md";

/// The speckit skills in the order `AGENTS.md` gives a new spec, then
/// the one that writes the code.
const FLOW: &[&str] = &[
    "specify",
    "clarify",
    "plan",
    "tasks",
    "analyze",
    "checklist",
    "implement",
];

/// A skill set sesh uses from someone else (ADR 0106 d7, d8): the sesh
/// skill that pins it, its repository, its licence as the README says
/// it, the paths its pin may take, and the upstream's own skill names,
/// which may not be folders in `.claude/skills/`. A new one, or a new
/// path, updates this map.
struct Pinned {
    skill: &'static str,
    repository: &'static str,
    licence: &'static str,
    paths: &'static [&'static str],
    upstream: &'static [&'static str],
}

const PINNED: &[Pinned] = &[
    Pinned {
        skill: "architecture-review",
        repository: "mattpocock/skills",
        licence: "MIT",
        paths: &[
            "LICENSE",
            "skills/engineering/improve-codebase-architecture",
            "skills/engineering/codebase-design",
            "skills/engineering/domain-modeling",
            "skills/productivity/grilling",
        ],
        upstream: &[
            "improve-codebase-architecture",
            "codebase-design",
            "domain-modeling",
            "grilling",
        ],
    },
    Pinned {
        skill: "rust-rules",
        repository: "leonardomso/rust-skills",
        licence: "MIT",
        paths: &["LICENSE", "SKILL.md", "rules", "references"],
        upstream: &["rust-skills"],
    },
    Pinned {
        skill: "rust-security-review",
        repository: "trailofbits/skills",
        licence: "CC BY-SA 4.0",
        paths: &["LICENSE", "plugins/rust-review"],
        upstream: &["rust-review"],
    },
];

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn read(file: &str) -> Option<String> {
    std::fs::read_to_string(root().join(file)).ok()
}

fn must_read(file: &str) -> String {
    read(file).unwrap_or_else(|| panic!("{file} is not there"))
}

/// The folders of a folder, by name, sorted.
fn folders(of: &str) -> Vec<String> {
    let mut names: Vec<String> = std::fs::read_dir(root().join(of))
        .unwrap_or_else(|_| panic!("{of} is not there"))
        .filter_map(Result::ok)
        .filter(|entry| entry.path().is_dir())
        .map(|entry| entry.file_name().to_string_lossy().into_owned())
        .collect();
    names.sort();
    names
}

/// The number a spec's folder or an ADR's file starts with.
fn number(name: &str) -> Option<u32> {
    let digits: String = name.chars().take_while(char::is_ascii_digit).collect();
    digits.parse().ok()
}

/// What speckit gives each file of a spec's folder.
struct Shape {
    spec_title: String,
    spec_sections: Vec<String>,
    plan_title: String,
    plan_sections: Vec<String>,
    tasks_title: String,
    requirements_title: String,
}

/// A template's title up to its placeholder: `# Tasks: [FEATURE NAME]`
/// gives `# Tasks: `.
fn title(template: &str, what: &str) -> Result<String, String> {
    template
        .lines()
        .map(str::trim)
        .find(|line| line.starts_with("# "))
        .and_then(|line| {
            line.split_once(": [")
                .map(|(before, _)| format!("{before}: "))
        })
        .ok_or_else(|| format!("{what} has no `# Title: [placeholder]` line"))
}

fn has_line(text: &str, line: &str) -> bool {
    text.lines().any(|l| l.trim_end() == line)
}

fn has_title(text: &str, title: &str) -> bool {
    text.lines()
        .any(|l| l.starts_with(title) && l.len() > title.len())
}

/// A task as the tasks template writes one: `- [ ] T001 …`, also ticked.
fn is_task(line: &str) -> bool {
    ["- [ ] T", "- [x] T", "- [X] T"].iter().any(|open| {
        line.trim_start()
            .strip_prefix(open)
            .is_some_and(|rest| rest.len() >= 3 && rest.chars().take(3).all(|c| c.is_ascii_digit()))
    })
}

impl Shape {
    /// Read from speckit's own files: the three templates, and the skill
    /// that writes the requirements checklist. An error names the file
    /// that no longer gives what the check looks for.
    fn from(spec: &str, plan: &str, tasks: &str, specify: &str) -> Result<Shape, String> {
        let spec_title = title(spec, "the spec template")?;
        if spec_title != "# Feature Specification: " {
            return Err(format!(
                "the spec template's title is now `{spec_title}`: read the specs again"
            ));
        }
        let spec_sections: Vec<String> = spec
            .lines()
            .map(str::trim_end)
            .filter(|line| line.starts_with("## ") && line.contains("*(mandatory)*"))
            .map(String::from)
            .collect();
        if spec_sections.is_empty() {
            return Err("the spec template marks no section *(mandatory)*".into());
        }
        // The constitution asks every plan for a Constitution Check; the
        // check looks for it only while the template still gives it.
        let check = "## Constitution Check";
        if !has_line(plan, check) {
            return Err(format!("the plan template has no `{check}`"));
        }
        if !tasks.lines().any(is_task) {
            return Err("the tasks template has no `- [ ] T001` task".into());
        }
        let requirements_title = specify
            .lines()
            .map(str::trim)
            .find(|line| line.starts_with("# Specification Quality Checklist: ["))
            .and_then(|line| line.split_once('['))
            .map(|(before, _)| before.to_string())
            .ok_or("the specify skill no longer writes `# Specification Quality Checklist: […]`")?;
        Ok(Shape {
            spec_title,
            spec_sections,
            plan_title: title(plan, "the plan template")?,
            plan_sections: vec![check.to_string()],
            tasks_title: title(tasks, "the tasks template")?,
            requirements_title,
        })
    }
}

/// What a spec's folder lacks of speckit's shape, one line a break.
/// `file` gives a file of the folder by its name, if it is there.
fn spec_breaks(folder: &str, file: &dyn Fn(&str) -> Option<String>, shape: &Shape) -> Vec<String> {
    let none: &[String] = &[];
    let wanted: [(&str, &str, &[String]); 4] = [
        (SPEC, &shape.spec_title, &shape.spec_sections),
        (PLAN, &shape.plan_title, &shape.plan_sections),
        (TASKS, &shape.tasks_title, none),
        (REQUIREMENTS, &shape.requirements_title, none),
    ];
    let mut breaks = Vec::new();
    for (name, title, sections) in wanted {
        let Some(text) = file(name) else {
            breaks.push(format!("specs/{folder}/ has no {name}"));
            continue;
        };
        if !has_title(&text, title) {
            breaks.push(format!(
                "specs/{folder}/{name} has no line starting `{title}`"
            ));
        }
        for section in sections {
            if !has_line(&text, section) {
                breaks.push(format!("specs/{folder}/{name} has no `{section}`"));
            }
        }
        if name == TASKS && !text.lines().any(is_task) {
            breaks.push(format!(
                "specs/{folder}/{name} has no numbered task (`- [ ] T001 …`)"
            ));
        }
    }
    breaks
}

/// What ties an ADR to its spec, or what is missing. `spec` gives a file
/// of a spec's folder, if the folder and the file are there.
fn adr_breaks(name: &str, text: &str, spec: &dyn Fn(&str, &str) -> Option<String>) -> Vec<String> {
    let digits: String = name.chars().take_while(char::is_ascii_digit).collect();
    let folder = text
        .lines()
        .find(|line| line.starts_with("- **Feature**:"))
        .and_then(|line| line.split_once("specs/"))
        .map(|(_, rest)| {
            rest.chars()
                .take_while(|c| c.is_ascii_alphanumeric() || *c == '-')
                .collect::<String>()
        })
        .filter(|folder| !folder.is_empty());
    let Some(folder) = folder else {
        return vec![format!(
            "ADR {digits} ({name}) has no `- **Feature**: specs/NNN-…` line"
        )];
    };
    if spec(&folder, SPEC).is_none() {
        return vec![format!(
            "ADR {digits} names specs/{folder}/, which has no {SPEC}"
        )];
    }
    [PLAN, TASKS]
        .into_iter()
        .filter(|file| !spec(&folder, file).is_some_and(|text| text.contains(&digits)))
        .map(|file| format!("ADR {digits}: specs/{folder}/{file} never names it"))
        .collect()
}

/// A numbered step at the top of `AGENTS.md`: from its `N. ` line to the
/// next step or heading.
fn step(agents: &str, n: u32) -> String {
    let open = format!("{n}. ");
    agents
        .lines()
        .skip_while(|line| !line.starts_with(&open))
        .enumerate()
        .take_while(|(i, line)| {
            *i == 0
                || !(line.starts_with("## ")
                    || line
                        .split_once(". ")
                        .is_some_and(|(d, _)| d.parse::<u32>().is_ok()))
        })
        .map(|(_, line)| line)
        .collect::<Vec<_>>()
        .join("\n")
}

/// What steps 2 and 3 of `AGENTS.md` lack of the speckit rule.
fn flow_breaks(agents: &str, has_skill: &dyn Fn(&str) -> bool) -> Vec<String> {
    let (two, three) = (step(agents, 2), step(agents, 3));
    let mut breaks = Vec::new();
    let mut last = 0;
    for skill in FLOW {
        let name = format!("speckit-{skill}");
        if !has_skill(&name) {
            breaks.push(format!(".claude/skills/{name}/ is not there"));
        }
        match two.find(&format!("`/{name}`")) {
            None => breaks.push(format!("step 2 doesn't name `/{name}`")),
            Some(at) if at < last => breaks.push(format!("step 2 names `/{name}` out of order")),
            Some(at) => last = at,
        }
    }
    for said in ["by hand", "SPECIFY_FEATURE_DIRECTORY", "SKILL.md"] {
        if !two.contains(said) {
            breaks.push(format!("step 2 doesn't say `{said}`"));
        }
    }
    for said in [
        "`/speckit-plan` names it",
        "`/speckit-tasks` gives it a task",
    ] {
        if !three.contains(said) {
            breaks.push(format!("step 3 doesn't say {said}"));
        }
    }
    breaks
}

/// A pin's lines by key: comments and blank lines aside.
fn pin_lines<'a>(pin: &'a str, key: &str) -> Vec<&'a str> {
    pin.lines()
        .map(str::trim)
        .filter(|line| !line.starts_with('#'))
        .filter_map(|line| line.split_once('='))
        .filter(|(k, _)| *k == key)
        .map(|(_, value)| value)
        .collect()
}

/// Where a pin differs from its row in the map.
fn pin_breaks(skill: &str, pin: &str) -> Vec<String> {
    let Some(row) = PINNED.iter().find(|row| row.skill == skill) else {
        return vec![format!(
            ".claude/skills/{skill}/pin has no row in the map in crates/sesh-cli/tests/specs.rs"
        )];
    };
    let mut breaks = Vec::new();
    let whole = |commit: &&str| {
        commit.len() == 40 && commit.chars().all(|c| matches!(c, '0'..='9' | 'a'..='f'))
    };
    let commits = pin_lines(pin, "commit");
    if commits.len() != 1 || !commits.iter().all(whole) {
        breaks.push(format!(
            "{skill}: the pin names one whole commit, never a branch, a tag or a short hash"
        ));
    }
    if pin_lines(pin, "repository") != [row.repository] {
        breaks.push(format!(
            "{skill}: the pin's repository is not {}",
            row.repository
        ));
    }
    let paths = pin_lines(pin, "path");
    for path in &paths {
        if !row.paths.contains(path) {
            breaks.push(format!(
                "{skill}: the pin takes {path}, which the map doesn't list"
            ));
        }
    }
    for path in row.paths {
        if paths.iter().filter(|p| *p == path).count() != 1 {
            breaks.push(format!("{skill}: the pin doesn't take {path} once"));
        }
    }
    breaks
}

/// The upstreams the README doesn't credit with their licence. A line
/// break between the two is nothing.
fn credit_breaks(readme: &str) -> Vec<String> {
    let flat = readme.split_whitespace().collect::<Vec<_>>().join(" ");
    PINNED
        .iter()
        .filter(|row| !flat.contains(&format!("`{}`, {}", row.repository, row.licence)))
        .map(|row| {
            format!(
                "the README doesn't credit `{}`, {}",
                row.repository, row.licence
            )
        })
        .collect()
}

fn shape() -> Shape {
    Shape::from(
        &must_read(".specify/templates/spec-template.md"),
        &must_read(".specify/templates/plan-template.md"),
        &must_read(".specify/templates/tasks-template.md"),
        &must_read(".claude/skills/speckit-specify/SKILL.md"),
    )
    .unwrap_or_else(|why| panic!("speckit's own files no longer give the shape: {why}"))
}

// ---------------------------------------------------------------- specs

/// A spec as the speckit skills leave one, by file.
fn made_by_speckit(file: &str) -> Option<String> {
    Some(
        match file {
            SPEC => {
                "# Feature Specification: A thing\n\n**Status**: Draft\n\n\
                 ## User Scenarios & Testing *(mandatory)*\n\n### User Story 1 - It works (Priority: P1)\n\n\
                 ## Requirements *(mandatory)*\n\n- **FR-001**: It MUST work.\n\n\
                 ## Success Criteria *(mandatory)*\n\n- **SC-001**: It works.\n"
            }
            PLAN => {
                "# Implementation Plan: A thing\n\n## Summary\n\nIt works.\n\n\
                 ## Constitution Check\n\n- **I.**: PASS.\n"
            }
            TASKS => "# Tasks: A thing\n\n## Phase 1: Setup\n\n- [x] T001 Make it\n- [ ] T002 [P] [US1] Test it\n",
            REQUIREMENTS => "# Specification Quality Checklist: A thing\n\n- [x] No implementation details\n",
            _ => return None,
        }
        .to_string(),
    )
}

#[test]
fn the_shape_comes_from_speckits_own_files() {
    let shape = shape();
    assert_eq!(shape.spec_title, "# Feature Specification: ");
    assert_eq!(
        shape.spec_sections,
        [
            "## User Scenarios & Testing *(mandatory)*",
            "## Requirements *(mandatory)*",
            "## Success Criteria *(mandatory)*"
        ]
    );
    assert_eq!(shape.plan_title, "# Implementation Plan: ");
    assert_eq!(shape.plan_sections, ["## Constitution Check"]);
    assert_eq!(shape.tasks_title, "# Tasks: ");
    assert_eq!(
        shape.requirements_title,
        "# Specification Quality Checklist: "
    );

    // A template that no longer gives what the check looks for fails it;
    // the check never passes by looking for a heading no template gives.
    let spec = must_read(".specify/templates/spec-template.md");
    let plan = must_read(".specify/templates/plan-template.md");
    let tasks = must_read(".specify/templates/tasks-template.md");
    let specify = must_read(".claude/skills/speckit-specify/SKILL.md");
    let planted = [
        (
            "a spec template without its title",
            Shape::from(
                &spec.replace("# Feature Specification: [", "# Spec: ["),
                &plan,
                &tasks,
                &specify,
            ),
        ),
        (
            "a spec template with no mandatory section",
            Shape::from(&spec.replace("*(mandatory)*", ""), &plan, &tasks, &specify),
        ),
        (
            "a plan template without the Constitution Check",
            Shape::from(
                &spec,
                &plan.replace("## Constitution Check", "## Gates"),
                &tasks,
                &specify,
            ),
        ),
        (
            "a tasks template without numbered tasks",
            Shape::from(&spec, &plan, &tasks.replace("- [ ] T", "- [ ] "), &specify),
        ),
        (
            "a specify skill that writes another checklist",
            Shape::from(
                &spec,
                &plan,
                &tasks,
                &specify.replace("# Specification Quality Checklist: ", "# Checklist: "),
            ),
        ),
    ];
    for (what, shape) in planted {
        assert!(shape.is_err(), "{what} still gives a shape");
    }
}

#[test]
fn a_spec_made_another_way_fails() {
    let shape = shape();
    let folder = "200-a-thing";
    assert_eq!(
        spec_breaks(folder, &made_by_speckit, &shape),
        Vec::<String>::new()
    );

    // Each file missing in turn.
    for missing in [SPEC, PLAN, TASKS, REQUIREMENTS] {
        let without = |file: &str| (file != missing).then(|| made_by_speckit(file)).flatten();
        let breaks = spec_breaks(folder, &without, &shape);
        assert_eq!(breaks.len(), 1, "{missing} missing: {breaks:?}");
        assert!(
            breaks[0].contains(folder) && breaks[0].contains(missing),
            "{breaks:?}"
        );
    }

    // A file that is there, written another way: what was swapped, and
    // the file the break must name.
    let planted: [(&str, &str, &str, &str); 7] = [
        (
            "a hand-written title",
            SPEC,
            "# Feature Specification: ",
            "# Spec: ",
        ),
        (
            "a mandatory section missing",
            SPEC,
            "## Success Criteria *(mandatory)*",
            "## Outcomes",
        ),
        (
            "a mandatory section unmarked",
            SPEC,
            "## Requirements *(mandatory)*",
            "## Requirements",
        ),
        (
            "a plan with a hand-written title",
            PLAN,
            "# Implementation Plan: ",
            "# Plan: ",
        ),
        (
            "a plan without a Constitution Check",
            PLAN,
            "## Constitution Check",
            "## Principles",
        ),
        ("tasks without a numbered task", TASKS, "T00", "task "),
        (
            "a checklist with another title",
            REQUIREMENTS,
            "# Specification Quality Checklist: ",
            "# Checklist: ",
        ),
    ];
    for (what, file, from, to) in planted {
        let changed = |name: &str| {
            made_by_speckit(name).map(|text| {
                if name == file {
                    text.replace(from, to)
                } else {
                    text
                }
            })
        };
        let breaks = spec_breaks(folder, &changed, &shape);
        assert_eq!(breaks.len(), 1, "{what}: {breaks:?}");
        assert!(
            breaks[0].contains(folder) && breaks[0].contains(file),
            "{what}: {breaks:?}"
        );
    }
    // tasks.md also needs its title.
    let untitled = |name: &str| {
        made_by_speckit(name).map(|text| {
            if name == TASKS {
                text.replace("# Tasks: ", "# To do: ")
            } else {
                text
            }
        })
    };
    assert_eq!(spec_breaks(folder, &untitled, &shape).len(), 1);
}

#[test]
fn every_spec_from_103_has_speckits_shape() {
    let shape = shape();
    let mut checked = 0;
    let mut breaks = Vec::new();
    for folder in folders("specs") {
        // Older specs are history: left alone, whatever their shape.
        if number(&folder).is_none_or(|n| n < FIRST_SPEC) {
            continue;
        }
        checked += 1;
        let file = |name: &str| read(&format!("specs/{folder}/{name}"));
        breaks.extend(spec_breaks(&folder, &file, &shape));
    }
    assert!(checked > 0, "no spec at or past {FIRST_SPEC} was found");
    assert!(
        breaks.is_empty(),
        "a spec's folder is made by the speckit skills, never by hand (AGENTS.md step 2, ADR 0106):\n{}",
        breaks.join("\n")
    );
    // Spec 102 has all four files and was made by hand in part: the
    // headings are what tell (specs/110 research R1), and it is below
    // the starting number, so it is left alone above.
    let file = |name: &str| read(&format!("specs/102-review-fixes/{name}"));
    assert!(!spec_breaks("102-review-fixes", &file, &shape).is_empty());
}

// ----------------------------------------------------------------- ADRs

#[test]
fn an_adr_outside_a_spec_fails() {
    let name = "0200-a-decision.md";
    let adr = "# 0200. A decision\n\n- **Status**: Proposed\n- **Feature**: specs/200-a-thing\n";
    let spec = |folder: &str, file: &str| {
        (folder == "200-a-thing").then(|| match file {
            PLAN => "ADR 0200 records it (AGENTS.md step 3).".to_string(),
            TASKS => "- [ ] T001 ADR 0200 and its row".to_string(),
            _ => "# Feature Specification: A thing".to_string(),
        })
    };
    assert_eq!(adr_breaks(name, adr, &spec), Vec::<String>::new());

    let no_line = adr.replace("- **Feature**: specs/200-a-thing\n", "");
    let elsewhere = adr.replace("specs/200-a-thing", "specs/201-not-there");
    let prose_only = adr.replace(
        "- **Feature**: specs/200-a-thing",
        "It belongs to specs/200-a-thing.",
    );
    for (what, text) in [
        ("no Feature line", no_line.as_str()),
        ("a folder that is not there", elsewhere.as_str()),
        ("a spec named only in prose", prose_only.as_str()),
    ] {
        let breaks = adr_breaks(name, text, &spec);
        assert_eq!(breaks.len(), 1, "{what}: {breaks:?}");
        assert!(breaks[0].contains("0200"), "{what}: {breaks:?}");
    }
    for silent in [PLAN, TASKS] {
        let spec = |folder: &str, file: &str| {
            spec(folder, file).map(|text| {
                if file == silent {
                    text.replace("0200", "0199")
                } else {
                    text
                }
            })
        };
        let breaks = adr_breaks(name, adr, &spec);
        assert_eq!(breaks.len(), 1, "{silent} doesn't name it: {breaks:?}");
        assert!(breaks[0].contains(silent), "{breaks:?}");
    }
}

#[test]
fn every_adr_from_0100_belongs_to_a_spec() {
    let mut names: Vec<String> = std::fs::read_dir(root().join("docs/decisions"))
        .expect("docs/decisions")
        .filter_map(Result::ok)
        .map(|entry| entry.file_name().to_string_lossy().into_owned())
        .filter(|name| name.ends_with(".md"))
        .collect();
    names.sort();
    let spec = |folder: &str, file: &str| read(&format!("specs/{folder}/{file}"));
    let mut checked = 0;
    let mut breaks = Vec::new();
    for name in names {
        if number(&name).is_none_or(|n| n < FIRST_ADR) {
            continue;
        }
        checked += 1;
        breaks.extend(adr_breaks(
            &name,
            &must_read(&format!("docs/decisions/{name}")),
            &spec,
        ));
    }
    assert!(checked > 0, "no ADR at or past {FIRST_ADR:04} was found");
    assert!(
        breaks.is_empty(),
        "an ADR is named by its spec's plan and written in one of its tasks (AGENTS.md step 3, ADR 0106):\n{}",
        breaks.join("\n")
    );
}

// ------------------------------------------------------------ AGENTS.md

#[test]
fn agents_md_names_the_speckit_flow_in_order() {
    let agents = must_read("AGENTS.md");
    let has_skill = |skill: &str| {
        root()
            .join(".claude/skills")
            .join(skill)
            .join("SKILL.md")
            .is_file()
    };
    assert_eq!(
        flow_breaks(&agents, &has_skill),
        Vec::<String>::new(),
        "AGENTS.md steps 2 and 3 say how a spec and an ADR are made (specs/110 contracts/agents-md.md)"
    );

    // Planted: a step without one of the skills, two in the wrong order,
    // a skill that is not in the repository, no word on a session with
    // no current spec, and an ADR with no place in the flow.
    let all = |_: &str| true;
    let planted = [
        (
            "no analyze",
            agents.replace("`/speckit-analyze`", "the analysis"),
        ),
        (
            "plan before clarify",
            agents
                .replacen("`/speckit-clarify`", "`/speckit-swap`", 1)
                .replacen("`/speckit-plan`", "`/speckit-clarify`", 1)
                .replacen("`/speckit-swap`", "`/speckit-plan`", 1),
        ),
        (
            "no current spec",
            agents.replace("SPECIFY_FEATURE_DIRECTORY", "THE_FOLDER"),
        ),
        (
            "an ADR outside the flow",
            agents.replace("`/speckit-tasks` gives it a task", "it gets written"),
        ),
    ];
    for (what, text) in planted {
        assert!(text != agents, "{what}: the planted case changed nothing");
        assert!(!flow_breaks(&text, &all).is_empty(), "{what} passes");
    }
    let none_installed = |skill: &str| skill != "speckit-checklist";
    assert!(!flow_breaks(&agents, &none_installed).is_empty());
}

// ----------------------------------------------------------------- pins

#[test]
fn every_pin_is_a_whole_commit_and_takes_only_its_paths() {
    let mut breaks = Vec::new();
    for skill in folders(".claude/skills") {
        if let Some(pin) = read(&format!(".claude/skills/{skill}/pin")) {
            breaks.extend(pin_breaks(&skill, &pin));
        }
    }
    for row in PINNED {
        for file in ["pin", "SKILL.md"] {
            if read(&format!(".claude/skills/{}/{file}", row.skill)).is_none() {
                breaks.push(format!(".claude/skills/{}/ has no {file}", row.skill));
            }
        }
    }
    assert!(
        breaks.is_empty(),
        "other people's skills are fetched at a pin, and the map above lists what each takes (ADR 0106):\n{}",
        breaks.join("\n")
    );

    // Planted.
    let sha = "0123456789abcdef0123456789abcdef01234567";
    let pin = |repository: &str, commit: &str, paths: &[&str]| {
        let mut text = format!("# a pin\nrepository={repository}\ncommit={commit}\n");
        for path in paths {
            text.push_str(&format!("path={path}\n"));
        }
        text
    };
    let row = &PINNED[1];
    assert_eq!(
        pin_breaks(row.skill, &pin(row.repository, sha, row.paths)),
        Vec::<String>::new()
    );
    let planted = [
        (
            "a branch as the commit",
            row.skill,
            pin(row.repository, "main", row.paths),
        ),
        (
            "a short hash",
            row.skill,
            pin(row.repository, &sha[..12], row.paths),
        ),
        (
            "another repository",
            row.skill,
            pin("someone/else", sha, row.paths),
        ),
        (
            "a path the map lacks",
            row.skill,
            pin(
                row.repository,
                sha,
                &["LICENSE", "SKILL.md", "rules", "references", "checks"],
            ),
        ),
        (
            "a path of the map left out",
            row.skill,
            pin(row.repository, sha, &["SKILL.md", "rules", "references"]),
        ),
        (
            "a pin with no row",
            "someone-elses-skill",
            pin(row.repository, sha, row.paths),
        ),
        (
            "two commits",
            row.skill,
            pin(row.repository, sha, row.paths) + &format!("commit={sha}\n"),
        ),
    ];
    for (what, skill, text) in planted {
        assert!(!pin_breaks(skill, &text).is_empty(), "{what} passes");
    }
}

#[test]
fn no_upstream_skill_is_in_the_repository() {
    let skills = folders(".claude/skills");
    for row in PINNED {
        for name in row.upstream {
            assert!(
                !skills.iter().any(|skill| skill == name),
                ".claude/skills/{name}/ is {}'s own: it is fetched at {}'s pin, never copied (ADR 0106)",
                row.repository,
                row.skill
            );
        }
        assert!(
            skills.iter().any(|skill| skill == row.skill),
            "no skill {}",
            row.skill
        );
    }
    // Where the fetch puts them is ignored by git, and so is what
    // rust-review writes by default.
    let ignored = must_read(".gitignore");
    for line in ["/target/", "/.rust-review-results/"] {
        assert!(
            ignored.lines().any(|l| l == line),
            ".gitignore has no {line}"
        );
    }
    // The fetch writes under target/ and nowhere a session loads skills from.
    let fetch = must_read("scripts/pinned-skills.py");
    assert!(fetch.contains(r#"DEST = ROOT / "target" / "pinned-skills""#));
    assert!(!fetch.contains("Path.home()") && !fetch.contains("expanduser"));
}

#[test]
fn the_readme_credits_every_upstream() {
    let readme = must_read("README.md");
    assert_eq!(credit_breaks(&readme), Vec::<String>::new());
    for row in PINNED {
        let without = readme.replace(row.repository, "someone/else");
        assert_eq!(
            credit_breaks(&without).len(),
            1,
            "{} uncredited passes",
            row.repository
        );
    }
    let relicensed = readme.replace("CC BY-SA 4.0", "MIT");
    assert!(!credit_breaks(&relicensed).is_empty());
}
