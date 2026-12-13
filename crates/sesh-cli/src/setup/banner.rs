//! The banner `sesh setup` opens with (specs/048 FR-012): an nfo-style
//! plate. The name shakes into place out of noise, glitches twice and
//! holds; around it is a circuit of nodes, and pulses run from a node on
//! one side, through the name, to a node on the other, as an agent's
//! calls go through the gateway; the words under it decrypt.
//! Drawn only on a terminal; animated and coloured only where the terminal takes
//! it. It is decoration: it asks nothing, reads nothing and says
//! nothing an operator needs.

use std::io::Write;
use std::time::Duration;

/// How the banner is shown.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    /// Not a terminal (a pipe, a log): nothing.
    Off,
    /// A terminal that takes no colour or cursor movement: the last
    /// frame, once, in plain characters.
    Plain,
    /// The frames in turn, in colour.
    Animated,
}

/// `NO_COLOR` (any value) and `TERM=dumb` are the terminal's way of
/// saying it wants plain text.
pub fn mode(is_terminal: bool, no_color: Option<&str>, term: Option<&str>) -> Mode {
    if !is_terminal {
        Mode::Off
    } else if no_color.is_some_and(|v| !v.is_empty()) || term == Some("dumb") {
        Mode::Plain
    } else {
        Mode::Animated
    }
}

/// The banner's width, and the rows of its scene.
const WIDTH: usize = 70;
const ROWS: usize = 9;
// It fits a terminal of 72 columns (FR-012).
const _: () = assert!(WIDTH <= 72);
/// The frames of the animation; the last is the still picture.
pub const FRAMES: usize = 34;
const FRAME_TIME: Duration = Duration::from_millis(60);

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Style {
    None,
    Bar,
    /// The name, coloured by its row.
    Name(usize),
    /// What the name is made of before it settles.
    Noise,
    /// A row of the name knocked sideways.
    Ghost,
    Shadow,
    Wire,
    Node,
    /// A pulse on a wire, by how far behind its head, and a node it
    /// leaves or reaches.
    Pulse(usize),
    Label,
    Value,
    Dots,
}

type Cell = (char, Style);

const NAME: [&str; 5] = [
    " ▄██████▄   ▄██████▄   ▄██████▄  ██       ",
    "██▀    ▀▀  ██▀    ██  ██▀    ▀▀  ██       ",
    "▀██████▄   ████████▀  ▀██████▄   ███████▄ ",
    "▄▄    ▀██  ██▄    ▄▄  ▄▄    ▀██  ██▀   ▀██",
    "▀██████▀   ▀██████▀   ▀██████▀   ██     ██",
];
const NAME_AT: (usize, usize) = (2, 14);

/// What the name and the words are made of before they settle.
const NOISE: [char; 12] = ['░', '▒', '▓', '#', '%', '/', '\\', '<', '>', '0', '1', 'x'];

/// The circuit's traces on the way in: each from a node, by its
/// corners, to the cell beside the name. The traces out are these,
/// mirrored. No two share a cell.
const TRACES: [&[(usize, usize)]; 7] = [
    &[(0, 1), (0, 6), (2, 6), (2, 12)],
    &[(2, 1), (2, 4), (3, 4), (3, 12)],
    &[(4, 1), (4, 12)],
    &[(6, 1), (6, 4), (5, 4), (5, 12)],
    &[(8, 1), (8, 6), (6, 6), (6, 12)],
    &[(0, 12), (0, 26), (1, 26)],
    &[(8, 14), (8, 30), (7, 30)],
];

/// How many pulses run, the cells one moves in a frame, and the cells
/// of its tail.
const PULSES: usize = 10;
const SPEED: usize = 4;
const TAIL: usize = 4;

/// One pulse: the frame it leaves its node, the trace it comes in by,
/// the trace it goes out by, and whether it starts on the right.
struct Pulse {
    start: usize,
    by: usize,
    to: usize,
    from_right: bool,
}

/// The pulses of one showing: from nodes picked by `seed`, on either
/// side, a new one every two frames or so. Every seed's pulses have
/// reached their nodes before the last frame.
fn pulses(seed: usize) -> Vec<Pulse> {
    (0..PULSES)
        .map(|k| Pulse {
            start: k * 2 + mix(seed, k, 11) % 2,
            by: mix(seed, k, 12) % TRACES.len(),
            to: mix(seed, k, 13) % TRACES.len(),
            from_right: mix(seed, k, 14) % 2 == 1,
        })
        .collect()
}

/// A trace's cells, node first. `out` mirrors it to the other side.
fn trace(n: usize, out: bool) -> Vec<(usize, usize)> {
    let mut cells: Vec<(usize, usize)> = vec![];
    for pair in TRACES[n].windows(2) {
        let ((r0, c0), (r1, c1)) = (pair[0], pair[1]);
        let steps = r0.abs_diff(r1) + c0.abs_diff(c1);
        for k in 0..=steps {
            let r = if r1 >= r0 {
                r0 + k.min(r1 - r0)
            } else {
                r0 - k.min(r0 - r1)
            };
            let c = if c1 >= c0 {
                c0 + k.min(c1 - c0)
            } else {
                c0 - k.min(c0 - c1)
            };
            if cells.last() != Some(&(r, c)) {
                cells.push((r, c));
            }
        }
    }
    if out {
        for cell in &mut cells {
            cell.1 = WIDTH - 1 - cell.1;
        }
    }
    cells
}

/// The line a trace draws in a cell, from the cells before and after
/// it; its last cell runs on into the name. `heavy` is a pulse's.
fn line(cells: &[(usize, usize)], k: usize, heavy: bool) -> char {
    let toward = |a: (usize, usize), b: (usize, usize)| -> u8 {
        if b.0 < a.0 {
            1
        } else if b.1 > a.1 {
            2
        } else if b.0 > a.0 {
            4
        } else {
            8
        }
    };
    let here = cells[k];
    let back = toward(here, cells[k - 1]);
    let on = match cells.get(k + 1) {
        Some(next) => toward(here, *next),
        // Straight on, into the name.
        None => toward(cells[k - 1], here),
    };
    let glyphs = if heavy {
        ['┃', '━', '┏', '┓', '┗', '┛']
    } else {
        ['│', '─', '┌', '┐', '└', '┘']
    };
    match back | on {
        5 | 1 | 4 => glyphs[0],
        6 => glyphs[2],
        12 => glyphs[3],
        3 => glyphs[4],
        9 => glyphs[5],
        _ => glyphs[1],
    }
}

/// A fixed scramble of three numbers: the same picture every time.
fn mix(a: usize, b: usize, c: usize) -> usize {
    let mut x = (a as u32)
        .wrapping_mul(0x9e37_79b1)
        .wrapping_add((b as u32).wrapping_mul(0x85eb_ca6b))
        .wrapping_add((c as u32).wrapping_mul(0xc2b2_ae35))
        .wrapping_add(0x5e5a);
    x ^= x >> 15;
    x = x.wrapping_mul(0x2c1b_3c6d);
    x ^= x >> 12;
    x = x.wrapping_mul(0x297a_2d39);
    x ^= x >> 15;
    x as usize
}

/// How far a row of the name is knocked sideways in a frame: a shake
/// that dies down as the name settles, then two late glitches.
fn knock(row: usize, frame: usize) -> isize {
    if frame < 10 {
        let reach = (13 - frame) / 4;
        (mix(row, frame, 3) % (2 * reach + 1)) as isize - reach as isize
    } else if (frame == 15 && (1..=2).contains(&row)) || (frame == 18 && row == 0) {
        3
    } else if (frame == 16 && row == 3) || (frame == 18 && row == 4) {
        -2
    } else {
        0
    }
}

fn scene(frame: usize, seed: usize) -> Vec<Vec<Cell>> {
    let last = frame + 1 >= FRAMES;
    let mut grid = vec![vec![(' ', Style::None); WIDTH]; ROWS];
    // The name: noise that settles, cell by cell, into its letters.
    for (i, row) in NAME.iter().enumerate() {
        let shift = if last { 0 } else { knock(i, frame) };
        for (j, ch) in row.chars().enumerate() {
            let settled = last || frame >= 2 + mix(i, j, 5) % 11;
            let cell = if settled {
                let style = if shift != 0 && frame >= 10 {
                    Style::Ghost
                } else {
                    Style::Name(i)
                };
                (ch != ' ').then_some((ch, style))
            } else {
                (ch != ' ' || mix(i, j, frame + 100).is_multiple_of(4))
                    .then(|| (NOISE[mix(i, j, frame) % NOISE.len()], Style::Noise))
            };
            let col = (NAME_AT.1 + j) as isize + shift;
            if let Some(cell) = cell
                && (0..WIDTH as isize).contains(&col)
            {
                grid[NAME_AT.0 + i][col as usize] = cell;
            }
        }
    }
    // Its shadow on the floor, once it has settled.
    let (floor, bottom) = (NAME_AT.0 + NAME.len(), NAME[NAME.len() - 1]);
    if frame >= 12 {
        for (j, ch) in bottom.chars().enumerate() {
            if ch != ' ' {
                grid[floor][NAME_AT.1 + j + 1] = ('░', Style::Shadow);
            }
        }
    }
    // The circuit: a node and a trace to the name, and the same out.
    for n in 0..TRACES.len() {
        for out in [false, true] {
            let cells = trace(n, out);
            grid[cells[0].0][cells[0].1] = ('○', Style::Node);
            for k in 1..cells.len() {
                grid[cells[k].0][cells[k].1] = (line(&cells, k, false), Style::Wire);
            }
        }
    }
    if last {
        return grid;
    }
    // The pulses: out of a node, down its trace, through the name (its
    // floor lights), and up another trace to a node on the far side.
    for pulse in pulses(seed) {
        if let Some(t) = frame.checked_sub(pulse.start) {
            draw_pulse(&mut grid, &pulse, t);
        }
    }
    grid
}

/// The frames from a pulse leaving its node to its far node going dark.
#[cfg(test)]
fn life(pulse: &Pulse) -> usize {
    let (inward, outward) = (
        trace(pulse.by, pulse.from_right),
        trace(pulse.to, !pulse.from_right),
    );
    inward.len().div_ceil(SPEED) + 1 + outward.len().div_ceil(SPEED) + 3
}

/// A pulse `t` frames after it left its node, drawn over the scene.
fn draw_pulse(grid: &mut [Vec<Cell>], pulse: &Pulse, t: usize) {
    let (floor, bottom) = (NAME_AT.0 + NAME.len(), NAME[NAME.len() - 1]);
    let (inward, mut outward) = (
        trace(pulse.by, pulse.from_right),
        trace(pulse.to, !pulse.from_right),
    );
    outward.reverse();
    let through = inward.len().div_ceil(SPEED);
    let arrives = through + 1 + outward.len().div_ceil(SPEED);
    if t < 3 {
        grid[inward[0].0][inward[0].1] = ('●', Style::Pulse(0));
    }
    if (through..through + 2).contains(&t) {
        for (j, ch) in bottom.chars().enumerate() {
            if ch != ' ' {
                grid[floor][NAME_AT.1 + j + 1] = ('▒', Style::Pulse(1));
            }
        }
    }
    if (arrives..arrives + 3).contains(&t) {
        let node = outward[outward.len() - 1];
        grid[node.0][node.1] = ('●', Style::Pulse(0));
    }
    // The node's own cell is not a line.
    for (cells, from, node) in [(&inward, 0, 0), (&outward, through + 1, outward.len() - 1)] {
        let Some(head) = t.checked_sub(from).map(|t| t * SPEED) else {
            continue;
        };
        for tail in 0..TAIL {
            let Some(k) = head
                .checked_sub(tail)
                .filter(|k| *k < cells.len() && *k != node)
            else {
                continue;
            };
            // A line is drawn from the node's end, whichever way the pulse runs.
            let glyph = if node == 0 {
                line(cells, k, true)
            } else {
                let mut towards_name = (*cells).clone();
                towards_name.reverse();
                line(&towards_name, cells.len() - 1 - k, true)
            };
            grid[cells[k].0][cells[k].1] = (glyph, Style::Pulse(tail));
        }
    }
}

/// A bar across the banner, fading at both ends, with `words` set in it.
fn bar(fill: char, words: &str) -> Vec<Cell> {
    let mut out: Vec<Cell> = "░▒▓".chars().map(|c| (c, Style::Bar)).collect();
    let inner = WIDTH - 6;
    if words.is_empty() {
        out.extend(std::iter::repeat_n((fill, Style::Bar), inner));
    } else {
        let label: Vec<char> = format!("▓▒░ {words} ░▒▓").chars().collect();
        let left = 4;
        out.extend(std::iter::repeat_n((fill, Style::Bar), left));
        for (k, c) in label.iter().enumerate() {
            let in_words = (4..label.len() - 4).contains(&k);
            out.push((*c, if in_words { Style::Value } else { Style::Bar }));
        }
        out.extend(std::iter::repeat_n(
            (fill, Style::Bar),
            inner - left - label.len(),
        ));
    }
    out.extend("▓▒░".chars().map(|c| (c, Style::Bar)));
    out
}

/// An nfo's line: a label, a leader of dots, a value. Its words come
/// out of noise, left to right, a line after the one above it.
fn leader(line: usize, label: &str, value: &str, frame: usize) -> Vec<Cell> {
    let dots = WIDTH - 8 - label.chars().count() - value.chars().count() - 2;
    let mut out: Vec<Cell> = vec![(' ', Style::None); 4];
    out.extend(label.chars().map(|c| (c, Style::Label)));
    out.push((' ', Style::None));
    out.extend(std::iter::repeat_n(('.', Style::Dots), dots));
    out.push((' ', Style::None));
    out.extend(value.chars().map(|c| (c, Style::Value)));
    out.extend([(' ', Style::None); 4]);
    if frame + 1 < FRAMES {
        for (j, cell) in out.iter_mut().enumerate() {
            let words = matches!(cell.1, Style::Label | Style::Value) && cell.0 != ' ';
            if words && frame * 5 < j + line * 8 + 8 {
                *cell = (NOISE[mix(line, j, frame) % NOISE.len()], Style::Noise);
            }
        }
    }
    out
}

fn rows(frame: usize, seed: usize) -> Vec<Vec<Cell>> {
    plate(
        scene(frame, seed),
        frame,
        &format!("sesh {} // setup", sesh_core::VERSION),
    )
}

/// The banner's rows around a scene: the bars, the title, the words.
fn plate(scene: Vec<Vec<Cell>>, frame: usize, title: &str) -> Vec<Vec<Cell>> {
    let mut out = vec![bar('█', "")];
    out.extend(scene);
    out.push(bar('█', title));
    for (line, (label, value)) in [
        ("agents", "untrusted"),
        ("the way out", "one gateway"),
        ("side effects", "on a person's yes"),
        ("secrets an agent holds", "none"),
    ]
    .into_iter()
    .enumerate()
    {
        out.push(leader(line, label, value, frame));
    }
    out.push(bar('▀', ""));
    out
}

/// The banner is monochrome: greys from the terminal's 256 colours.
/// The name's, top to bottom.
const NAME_COLOURS: [u8; 5] = [255, 253, 251, 249, 247];

fn colour(style: Style) -> Option<String> {
    let code = match style {
        Style::None => return None,
        Style::Bar => 250,
        Style::Name(row) => NAME_COLOURS[row.min(NAME_COLOURS.len() - 1)],
        Style::Noise => 255,
        Style::Ghost => 241,
        Style::Shadow => 237,
        Style::Wire => 238,
        Style::Node => 245,
        Style::Pulse(behind) => [255, 252, 248, 244][behind.min(3)],
        Style::Label => 245,
        Style::Value => 255,
        Style::Dots => 236,
    };
    Some(format!("\x1b[38;5;{code}m"))
}

/// One frame as text, a line a row. `seed` picks the pulses; the last
/// frame is the same for every seed.
pub fn frame(n: usize, coloured: bool, seed: usize) -> String {
    let mut out = String::new();
    for row in rows(n, seed) {
        let mut current = Style::None;
        for (ch, style) in row {
            if coloured && style != current {
                out.push_str(&colour(style).unwrap_or_else(|| "\x1b[0m".into()));
                current = style;
            }
            out.push(ch);
        }
        if coloured {
            out.push_str("\x1b[0m");
        }
        out.push('\n');
    }
    out
}

/// Shows the banner. `seed` picks this showing's pulses; `pause` waits
/// between frames.
pub fn play(
    out: &mut dyn Write,
    mode: Mode,
    seed: usize,
    pause: &dyn Fn(Duration),
) -> std::io::Result<()> {
    match mode {
        Mode::Off => {}
        Mode::Plain => out.write_all(frame(FRAMES - 1, false, seed).as_bytes())?,
        Mode::Animated => {
            for n in 0..FRAMES {
                let text = frame(n, true, seed);
                out.write_all(text.as_bytes())?;
                out.flush()?;
                if n + 1 < FRAMES {
                    pause(FRAME_TIME);
                    // Back to the first row, to draw the next over it.
                    write!(out, "\x1b[{}A", text.lines().count())?;
                }
            }
        }
    }
    out.flush()
}

#[cfg(test)]
mod svg;

#[cfg(test)]
mod tests {
    use super::*;

    fn stripped(text: &str) -> String {
        let mut out = String::new();
        let mut chars = text.chars();
        while let Some(c) = chars.next() {
            if c == '\x1b' {
                for e in chars.by_ref() {
                    if e.is_ascii_alphabetic() {
                        break;
                    }
                }
            } else {
                out.push(c);
            }
        }
        out
    }

    #[test]
    fn every_frame_is_one_size_and_fits_a_terminal() {
        let height = frame(0, false, 7).lines().count();
        for n in 0..FRAMES {
            let text = frame(n, false, 7);
            assert_eq!(text.lines().count(), height, "frame {n}");
            for line in text.lines() {
                assert_eq!(line.chars().count(), WIDTH, "frame {n}: {line}");
            }
            assert!(!text.contains('\x1b'), "plain frame {n} holds an escape");
            // In colour it is the same picture.
            assert_eq!(stripped(&frame(n, true, 7)), text, "frame {n}");
        }
    }

    #[test]
    fn the_name_and_the_words_settle_out_of_noise() {
        let first = frame(0, false, 7);
        let last = frame(FRAMES - 1, false, 7);
        // Nothing of the name at first; all of it, unshaken, at the end.
        for row in NAME {
            assert!(!first.contains(row.trim()), "{first}");
            assert!(last.contains(row.trim_end()), "{row}\n{last}");
        }
        for words in ["untrusted", "one gateway", "on a person's yes", "none"] {
            assert!(!first.contains(words), "{first}");
            assert!(last.contains(words), "{last}");
        }
        // The still picture holds no noise and no knocked row.
        let still = frame(FRAMES - 1, true, 7);
        assert!(!still.contains("38;5;241m"));
        assert!(frame(15, true, 7).contains("38;5;241m"), "no glitch");
        // Monochrome: every colour is one of the terminal's greys.
        for n in 0..FRAMES {
            for code in frame(n, true, 7).split("\x1b[38;5;").skip(1) {
                let code: u8 = code.split('m').next().unwrap().parse().unwrap();
                assert!(code >= 232, "frame {n} uses colour {code}");
            }
        }
        // The name is lowercase, always.
        assert!(last.contains("sesh ") && !last.contains("Sesh") && !last.contains("SESH"));
        assert!(last.contains(sesh_core::VERSION));
    }

    #[test]
    fn every_pulse_goes_through_the_name() {
        // The circuit says what sesh is: no trace joins the two sides
        // but through the name, and no two traces share a cell.
        let name_cols = NAME_AT.1..NAME_AT.1 + NAME[0].chars().count();
        let mut seen = std::collections::BTreeSet::new();
        for n in 0..TRACES.len() {
            for out in [false, true] {
                let cells = trace(n, out);
                for (r, c) in &cells {
                    assert!(*r < ROWS && *c < WIDTH, "trace {n} leaves the scene");
                    let in_name =
                        (NAME_AT.0..NAME_AT.0 + NAME.len()).contains(r) && name_cols.contains(c);
                    assert!(!in_name, "trace {n} crosses the name");
                    assert!(seen.insert((*r, *c)), "trace {n} shares ({r}, {c})");
                }
                // It ends beside the name, or just above or below it.
                let (r, c) = cells[cells.len() - 1];
                let beside = c + 2 == name_cols.start || c == name_cols.end + 1;
                let over =
                    name_cols.contains(&c) && (r + 1 == NAME_AT.0 || r == NAME_AT.0 + NAME.len());
                assert!(beside || over, "trace {n} ends at ({r}, {c})");
                // One side's traces stay on that side of the name's middle.
                let middle = WIDTH / 2;
                assert!(
                    cells.iter().all(|(_, c)| (*c >= middle) == out),
                    "trace {n}"
                );
            }
        }
        // Pulses run while it plays, and the still picture has none:
        // only the traces and their empty nodes.
        let moving = frame(5, false, 7);
        assert!(moving.contains('●') && moving.contains('━'), "{moving}");
        let still = frame(FRAMES - 1, false, 7);
        for pulse in ['●', '━', '┃', '┏', '┓', '┗', '┛'] {
            assert!(!still.contains(pulse), "{pulse} in the still picture");
        }
        assert_eq!(still.matches('○').count(), 2 * TRACES.len());
        // Whatever the seed, every pulse has reached its node, and its
        // node has gone dark again, before the last frame.
        let (mut left, mut right) = (0, 0);
        for seed in 0..300 {
            for p in pulses(seed) {
                let (inward, outward) = (trace(p.by, p.from_right), trace(p.to, !p.from_right));
                let ends =
                    p.start + inward.len().div_ceil(SPEED) + 1 + outward.len().div_ceil(SPEED) + 3;
                assert!(ends < FRAMES, "seed {seed}: a pulse is cut short");
                if p.from_right {
                    right += 1;
                } else {
                    left += 1;
                }
            }
        }
        // They start on either side, about as often.
        assert!(
            left > 1000 && right > 1000,
            "{left} from the left, {right} from the right"
        );
        // Two showings differ while they play and end on the same picture.
        assert_ne!(frame(8, false, 1), frame(8, false, 2));
        assert_eq!(frame(FRAMES - 1, true, 1), frame(FRAMES - 1, true, 2));
    }

    #[test]
    fn it_is_drawn_only_where_it_can_be() {
        assert_eq!(mode(false, None, Some("xterm-256color")), Mode::Off);
        assert_eq!(mode(true, None, Some("xterm-256color")), Mode::Animated);
        assert_eq!(mode(true, None, None), Mode::Animated);
        assert_eq!(mode(true, Some("1"), Some("xterm")), Mode::Plain);
        assert_eq!(mode(true, Some(""), Some("xterm")), Mode::Animated);
        assert_eq!(mode(true, None, Some("dumb")), Mode::Plain);

        let waits = std::cell::Cell::new(0);
        let pause = |_: Duration| waits.set(waits.get() + 1);
        let mut out = Vec::new();
        play(&mut out, Mode::Off, 7, &pause).unwrap();
        assert!(out.is_empty());
        play(&mut out, Mode::Plain, 7, &pause).unwrap();
        assert_eq!(String::from_utf8(out).unwrap(), frame(FRAMES - 1, false, 7));
        assert_eq!(waits.get(), 0);
        let mut out = Vec::new();
        play(&mut out, Mode::Animated, 7, &pause).unwrap();
        let text = String::from_utf8(out).unwrap();
        assert_eq!(waits.get(), FRAMES - 1);
        // Each frame but the last is drawn over; the last one stays.
        let height = frame(0, false, 7).lines().count();
        assert_eq!(text.matches(&format!("\x1b[{height}A")).count(), FRAMES - 1);
        assert!(text.ends_with(&frame(FRAMES - 1, true, 7)));
    }
}
