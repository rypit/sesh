//! The banner as a looping SVG for the README (`docs/banner.svg`). The
//! name settles out of noise once, as `sesh setup` shows it; then pulses
//! run round the circuit for as long as the page is open. It is drawn
//! from the banner's own cells, so the picture and the terminal's never
//! drift apart, and it follows the reader's light or dark theme as
//! `docs/architecture.svg` does: one file, a `prefers-color-scheme`
//! media query in its style. Blocks, lines and nodes are shapes, not
//! characters, so no font can misalign them; only the words are text.
//!
//! `SESH_WRITE_BANNER=1 cargo test -p sesh-cli readme_banner` writes it;
//! the test fails when the committed file is stale.

use super::*;
use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;

/// The title in the README's bar: no version, which would go stale.
const TITLE: &str = "sesh // local-first agents";
/// The seed of the pulses while the name settles.
const SEED: usize = 7;
/// The frames of one turn of the circuit after the name has settled,
/// and the pulses in it.
const CYCLE: usize = 120;
const CYCLE_PULSES: usize = 14;
/// A cell, in the SVG's units.
const W: usize = 10;
const H: usize = 20;

/// The greys the banner uses, by the terminal's code: light theme, then
/// dark. Dark is the terminal's own grey; light is the same grey turned
/// over, so what is bright on dark is dark on light.
fn grey(code: u8) -> (String, String) {
    let level = 8 + 10 * (code as usize - 232);
    let light = 263 - level;
    (
        format!("#{light:02x}{light:02x}{light:02x}"),
        format!("#{level:02x}{level:02x}{level:02x}"),
    )
}

fn code(style: Style) -> Option<u8> {
    colour(style).map(|c| {
        c.trim_start_matches("\x1b[38;5;")
            .trim_end_matches('m')
            .parse()
            .unwrap()
    })
}

type Grid = Vec<Vec<Cell>>;

/// The frames while the name settles; the last is the still picture.
fn intro() -> Vec<Grid> {
    (0..FRAMES)
        .map(|n| plate(scene(n, SEED), n, TITLE))
        .collect()
}

/// The pulses of one turn of the circuit: each ends before the turn
/// does, so the turn starts again from the still picture, seamlessly.
fn cycle_pulses() -> Vec<Pulse> {
    let mut out = vec![];
    for k in 0..CYCLE_PULSES {
        let seed = SEED + 1 + k / PULSES;
        let mut p = pulses(seed).remove(k % PULSES);
        p.start = 4 + k * 7 + mix(seed, k, 21) % 4;
        out.push(p);
    }
    out
}

/// One frame of the circuit's turn: the still picture with its pulses.
fn turn(f: usize) -> Grid {
    let mut grid = scene(FRAMES - 1, SEED);
    for p in cycle_pulses() {
        if let Some(t) = f.checked_sub(p.start) {
            draw_pulse(&mut grid, &p, t);
        }
    }
    plate(grid, FRAMES - 1, TITLE)
}

/// Draws cells as shapes and text, a group per grey.
fn draw(cells: &[(usize, usize, Cell)]) -> String {
    #[derive(Default)]
    struct Ink {
        solid: String,
        shades: [String; 3],
        light: String,
        heavy: String,
        rings: Vec<(usize, usize)>,
        dots: Vec<(usize, usize)>,
        text: Vec<(usize, usize, char)>, // row, x, letter
    }
    let mut inks: BTreeMap<u8, Ink> = BTreeMap::new();
    // Runs of one glyph along a row are drawn as one shape.
    let mut k = 0;
    while k < cells.len() {
        let (r, c, (ch, style)) = cells[k];
        let mut run = 1;
        while k + run < cells.len() && {
            let (r2, c2, cell2) = cells[k + run];
            r2 == r && c2 == c + run && cell2 == (ch, style)
        } {
            run += 1;
        }
        let Some(grey) = code(style) else {
            k += run;
            continue;
        };
        let ink = inks.entry(grey).or_default();
        let (x, y, cx, cy) = (c * W, r * H, c * W + W / 2, r * H + H / 2);
        let w = run * W;
        match ch {
            '█' => write!(ink.solid, "M{x} {y}h{w}v{H}h-{w}z").unwrap(),
            '▀' => write!(ink.solid, "M{x} {y}h{w}v{}h-{w}z", H / 2).unwrap(),
            '▄' => write!(ink.solid, "M{x} {cy}h{w}v{}h-{w}z", H / 2).unwrap(),
            '░' | '▒' | '▓' => {
                let s = "░▒▓".chars().position(|s| s == ch).unwrap();
                write!(ink.shades[s], "M{x} {y}h{w}v{H}h-{w}z").unwrap()
            }
            '─' | '━' => {
                let path = if ch == '─' {
                    &mut ink.light
                } else {
                    &mut ink.heavy
                };
                write!(path, "M{x} {cy}h{w}").unwrap()
            }
            '│' | '┃' | '┌' | '┏' | '┐' | '┓' | '└' | '┗' | '┘' | '┛' => {
                for n in 0..run {
                    let (x, cx) = (x + n * W, cx + n * W);
                    let heavy = "┃┏┓┗┛".contains(ch);
                    let path = if heavy {
                        &mut ink.heavy
                    } else {
                        &mut ink.light
                    };
                    match ch {
                        '│' | '┃' => write!(path, "M{cx} {y}v{H}"),
                        '┌' | '┏' => write!(path, "M{} {cy}H{cx}V{}", x + W, y + H),
                        '┐' | '┓' => write!(path, "M{x} {cy}H{cx}V{}", y + H),
                        '└' | '┗' => write!(path, "M{} {cy}H{cx}V{y}", x + W),
                        _ => write!(path, "M{x} {cy}H{cx}V{y}"),
                    }
                    .unwrap();
                }
            }
            '○' => (0..run).for_each(|n| ink.rings.push((cx + n * W, cy))),
            '●' => (0..run).for_each(|n| ink.dots.push((cx + n * W, cy))),
            ' ' => {}
            _ => (0..run).for_each(|n| ink.text.push((r, x + n * W, ch))),
        }
        k += run;
    }
    let mut out = String::new();
    for (grey, mut ink) in inks {
        write!(out, "<g class=\"g{grey}\">").unwrap();
        if !ink.solid.is_empty() {
            write!(out, "<path d=\"{}\"/>", ink.solid).unwrap();
        }
        for (s, d) in ink.shades.iter().enumerate() {
            if !d.is_empty() {
                write!(out, "<path class=\"s{s}\" d=\"{d}\"/>").unwrap();
            }
        }
        if !ink.light.is_empty() {
            write!(out, "<path class=\"l\" d=\"{}\"/>", ink.light).unwrap();
        }
        if !ink.heavy.is_empty() {
            write!(out, "<path class=\"h\" d=\"{}\"/>", ink.heavy).unwrap();
        }
        for (x, y) in ink.rings {
            write!(out, "<circle class=\"o\" cx=\"{x}\" cy=\"{y}\" r=\"3.5\"/>").unwrap();
        }
        for (x, y) in ink.dots {
            write!(out, "<circle cx=\"{x}\" cy=\"{y}\" r=\"4.5\"/>").unwrap();
        }
        // The words: a text for each run of letters, stretched to fill
        // its cells exactly, so no font's widths can move a letter.
        ink.text.sort();
        let mut k = 0;
        while k < ink.text.len() {
            let (r, x, _) = ink.text[k];
            let mut run = 1;
            while k + run < ink.text.len()
                && ink.text[k + run].0 == r
                && ink.text[k + run].1 == x + run * W
            {
                run += 1;
            }
            let word: String = ink.text[k..k + run]
                .iter()
                .map(|(_, _, ch)| match ch {
                    '<' => "&lt;".to_string(),
                    '>' => "&gt;".to_string(),
                    '&' => "&amp;".to_string(),
                    '\'' => "&#39;".to_string(),
                    c => c.to_string(),
                })
                .collect();
            let y = r * H + 15;
            if run == 1 {
                write!(out, "<text x=\"{}\" y=\"{y}\">{word}</text>", x + 1).unwrap();
            } else {
                write!(
                    out,
                    "<text x=\"{}\" y=\"{y}\" textLength=\"{}\">{word}</text>",
                    x + 1,
                    run * W - 2
                )
                .unwrap();
            }
            k += run;
        }
        out.push_str("</g>");
    }
    out
}

/// The SMIL that shows an element in the given frames of a timeline of
/// `frames` frames, and hides it in the others.
fn shown_in(on: &BTreeSet<usize>, frames: usize) -> (String, String) {
    let (mut values, mut times) = (vec![], vec![]);
    let mut last = None;
    for f in 0..frames {
        let v = on.contains(&f);
        if last != Some(v) {
            values.push(if v { "visible" } else { "hidden" });
            let t = f as f64 / frames as f64;
            times.push(format!("{}", (t * 10000.0).round() / 10000.0));
            last = Some(v);
        }
    }
    (values.join(";"), times.join(";"))
}

pub fn svg() -> String {
    let intro = intro();
    let turn: Vec<Grid> = (0..CYCLE).map(turn).collect();
    let still = &intro[FRAMES - 1];
    let (rows, cols) = (still.len(), WIDTH);
    let at = |g: &Grid, r: usize, c: usize| g[r][c];
    // A pulse is drawn over the still picture, so where it lights a
    // wire, a node or the floor nothing need be taken away.
    let lit = |cell: Cell, s: Cell| matches!(cell.1, Style::Pulse(_)) && s.0 != ' ';
    // The cells that change while the name settles, other than by a
    // pulse: each row of them is drawn whole, as it looks in a frame.
    // The rest of the still picture is drawn once.
    let mut fixed = vec![];
    let mut settles: BTreeSet<(usize, usize)> = BTreeSet::new();
    for r in 0..rows {
        for c in 0..cols {
            let s = at(still, r, c);
            if intro
                .iter()
                .any(|g| at(g, r, c) != s && !lit(at(g, r, c), s))
            {
                settles.insert((r, c));
            } else if s.0 != ' ' {
                fixed.push((r, c, s));
            }
        }
    }
    let frame_ms = FRAME_TIME.as_millis() as usize;
    let settled = (FRAMES - 1) * frame_ms;
    // A look for each row in each frame, shown in its frames: the
    // settling cells, and the pulses over the still picture.
    let states = |frames: &[Grid]| {
        let mut looks: BTreeMap<Vec<(usize, usize, Cell)>, BTreeSet<usize>> = BTreeMap::new();
        for (f, g) in frames.iter().enumerate() {
            for r in 0..rows {
                let (mut settling, mut pulsing) = (vec![], vec![]);
                for c in 0..cols {
                    let (cell, s) = (at(g, r, c), at(still, r, c));
                    if settles.contains(&(r, c)) {
                        if cell.0 != ' ' {
                            settling.push((r, c, cell));
                        }
                    } else if cell != s && lit(cell, s) {
                        pulsing.push((r, c, cell));
                    }
                }
                for cells in [settling, pulsing] {
                    if !cells.is_empty() {
                        looks.entry(cells).or_default().insert(f);
                    }
                }
            }
        }
        // Looks shown in the same frames share one element.
        let mut shared: BTreeMap<BTreeSet<usize>, Vec<(usize, usize, Cell)>> = BTreeMap::new();
        for (cells, on) in looks {
            shared.entry(on).or_default().extend(cells);
        }
        for cells in shared.values_mut() {
            cells.sort();
        }
        shared
    };
    let mut out = String::new();
    let (width, height) = (cols * W, rows * H);
    write!(
        out,
        "<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 {width} {height}\" \
         width=\"{width}\" height=\"{height}\" role=\"img\" aria-label=\"sesh: the \
         name settles out of noise inside a circuit, and pulses run from one side, \
         through the name, to the other, as an agent's calls go through the gateway\">"
    )
    .unwrap();
    // The theme, as docs/architecture.svg does it.
    let greys: BTreeSet<u8> = intro
        .iter()
        .chain(&turn)
        .flatten()
        .flatten()
        .filter_map(|(_, s)| code(*s))
        .collect();
    let (mut light, mut dark) = (String::new(), String::new());
    for g in &greys {
        let (l, d) = grey(*g);
        write!(light, "--g{g}:{l};").unwrap();
        write!(dark, "--g{g}:{d};").unwrap();
    }
    write!(
        out,
        "<style>svg{{{light}}}@media (prefers-color-scheme: dark){{svg{{{dark}}}}}"
    )
    .unwrap();
    for g in &greys {
        write!(out, ".g{g}{{fill:var(--g{g});stroke:var(--g{g})}}").unwrap();
    }
    out.push_str(
        "path,circle,text{stroke:none}.l,.h,.o{fill:none;stroke:inherit}\
         .l,.o{stroke-width:1.5}.h{stroke-width:3}.s0{opacity:.3}.s1{opacity:.55}.s2{opacity:.8}\
         text{font:16px ui-monospace,SFMono-Regular,Menlo,Consolas,'Liberation Mono',monospace;\
         }.r{display:none}\
         @media (prefers-reduced-motion: reduce){.m{display:none}.r{display:inline}}</style>",
    );
    let fixed_svg = draw(&fixed);
    out.push_str(&fixed_svg);
    // Moving: the name settling, once; then the circuit, turning.
    out.push_str("<g class=\"m\">");
    for (on, cells) in states(&intro[..FRAMES - 1]) {
        let (values, times) = shown_in(&on, FRAMES - 1);
        write!(
            out,
            "<g visibility=\"hidden\">{}<animate attributeName=\"visibility\" \
             values=\"{values};hidden\" keyTimes=\"{times};1\" dur=\"{settled}ms\" \
             calcMode=\"discrete\" fill=\"freeze\"/></g>",
            draw(&cells)
        )
        .unwrap();
    }
    let settled_cells: Vec<(usize, usize, Cell)> = settles
        .iter()
        .filter(|(r, c)| still[*r][*c].0 != ' ')
        .map(|(r, c)| (*r, *c, still[*r][*c]))
        .collect();
    write!(
        out,
        "<g visibility=\"hidden\">{}<set attributeName=\"visibility\" to=\"visible\" \
         begin=\"{settled}ms\" fill=\"freeze\"/></g>",
        draw(&settled_cells)
    )
    .unwrap();
    let cycle_ms = CYCLE * frame_ms;
    for (on, cells) in states(&turn) {
        let (values, times) = shown_in(&on, CYCLE);
        write!(
            out,
            "<g visibility=\"hidden\">{}<animate attributeName=\"visibility\" \
             values=\"{values}\" keyTimes=\"{times}\" begin=\"{settled}ms\" \
             dur=\"{cycle_ms}ms\" calcMode=\"discrete\" repeatCount=\"indefinite\"/></g>",
            draw(&cells)
        )
        .unwrap();
    }
    out.push_str("</g>");
    // Still, for a reader who asks for less motion.
    let rest: Vec<(usize, usize, Cell)> = settles
        .iter()
        .filter(|(r, c)| still[*r][*c].0 != ' ')
        .map(|(r, c)| (*r, *c, still[*r][*c]))
        .collect();
    writeln!(out, "<g class=\"r\">{}</g></svg>", draw(&rest)).unwrap();
    out
}

#[test]
fn the_readme_banner_is_current() {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/banner.svg");
    let svg = svg();
    if std::env::var_os("SESH_WRITE_BANNER").is_some() {
        std::fs::write(&path, &svg).unwrap();
    }
    let committed = std::fs::read_to_string(&path).unwrap_or_default();
    assert!(
        committed == svg,
        "docs/banner.svg is stale: SESH_WRITE_BANNER=1 cargo test -p sesh-cli readme_banner"
    );
}

#[test]
fn the_readme_banner_loops_and_stays_small() {
    // Every pulse of a turn is over before the turn ends, so the turn
    // starts again from the still picture.
    for p in cycle_pulses() {
        assert!(p.start + life(&p) <= CYCLE, "a pulse runs past the turn");
    }
    let still = &intro()[FRAMES - 1];
    assert_eq!(&turn(0), still);
    // As the circuit turns, only pulses change it, each over a line, a
    // node or the floor of the still picture.
    for f in 0..CYCLE {
        for (row, was) in turn(f).iter().zip(still) {
            for (cell, s) in row.iter().zip(was) {
                assert!(cell == s || (matches!(cell.1, Style::Pulse(_)) && s.0 != ' '));
            }
        }
    }
    let svg = svg();
    // GitHub shows it as an image: nothing it would strip or block.
    for banned in [
        "<script",
        "href",
        "url(",
        "@import",
        "<image",
        "<foreignObject",
    ] {
        assert!(!svg.contains(banned), "{banned}");
    }
    assert!(svg.contains("@media (prefers-color-scheme: dark)"));
    assert!(svg.contains("prefers-reduced-motion"));
    assert!(svg.len() < 250_000, "{} bytes", svg.len());
}
