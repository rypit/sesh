//! The banner `sesh setup` opens with (specs/048 FR-012): an nfo-style
//! plate. The name shakes into place out of noise, with digits raining
//! behind it, glitches twice and holds; the words under it decrypt.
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
pub const FRAMES: usize = 24;
const FRAME_TIME: Duration = Duration::from_millis(60);

#[derive(Clone, Copy, PartialEq, Eq)]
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
    Rain,
    RainHead,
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
const RAIN: [char; 4] = ['0', '1', ':', '.'];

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

fn scene(frame: usize) -> Vec<Vec<Cell>> {
    let last = frame + 1 >= FRAMES;
    let mut grid = vec![vec![(' ', Style::None); WIDTH]; ROWS];
    // Rain behind the name: columns of digits falling.
    for c in 0..WIDTH {
        if !mix(c, 7, 0).is_multiple_of(3) {
            continue;
        }
        let head = (frame + mix(c, 1, 0) % 16) % 16;
        for tail in 0..4 {
            let Some(r) = head.checked_sub(tail).filter(|r| *r < ROWS) else {
                continue;
            };
            let glyph = RAIN[mix(c, r, frame / 2) % RAIN.len()];
            let style = if tail == 0 && !last {
                Style::RainHead
            } else {
                Style::Rain
            };
            grid[r][c] = (glyph, style);
        }
    }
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
            } else if (0..WIDTH as isize).contains(&col) {
                // The name's own gaps hide the rain behind them.
                grid[NAME_AT.0 + i][col as usize] = (' ', Style::None);
            }
        }
    }
    // Its shadow on the floor, once it has settled.
    if frame >= 12 {
        let (floor, bottom) = (NAME_AT.0 + NAME.len(), NAME[NAME.len() - 1]);
        for (j, ch) in bottom.chars().enumerate() {
            if ch != ' ' && NAME_AT.1 + j + 1 < WIDTH {
                grid[floor][NAME_AT.1 + j + 1] = ('░', Style::Shadow);
            }
        }
    }
    grid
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

fn rows(frame: usize) -> Vec<Vec<Cell>> {
    let title = format!("sesh {} // setup", sesh_core::VERSION);
    let mut out = vec![bar('█', "")];
    out.extend(scene(frame));
    out.push(bar('█', &title));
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
        Style::Rain => 236,
        Style::RainHead => 243,
        Style::Label => 245,
        Style::Value => 255,
        Style::Dots => 236,
    };
    Some(format!("\x1b[38;5;{code}m"))
}

/// One frame as text, a line a row.
pub fn frame(n: usize, coloured: bool) -> String {
    let mut out = String::new();
    for row in rows(n) {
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

/// Shows the banner. `pause` waits between frames.
pub fn play(out: &mut dyn Write, mode: Mode, pause: &dyn Fn(Duration)) -> std::io::Result<()> {
    match mode {
        Mode::Off => {}
        Mode::Plain => out.write_all(frame(FRAMES - 1, false).as_bytes())?,
        Mode::Animated => {
            for n in 0..FRAMES {
                let text = frame(n, true);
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
        let height = frame(0, false).lines().count();
        for n in 0..FRAMES {
            let text = frame(n, false);
            assert_eq!(text.lines().count(), height, "frame {n}");
            for line in text.lines() {
                assert_eq!(line.chars().count(), WIDTH, "frame {n}: {line}");
            }
            assert!(!text.contains('\x1b'), "plain frame {n} holds an escape");
            // In colour it is the same picture.
            assert_eq!(stripped(&frame(n, true)), text, "frame {n}");
        }
    }

    #[test]
    fn the_name_and_the_words_settle_out_of_noise() {
        let first = frame(0, false);
        let last = frame(FRAMES - 1, false);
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
        let still = frame(FRAMES - 1, true);
        assert!(!still.contains("38;5;241m") && !still.contains("38;5;243m"));
        assert!(frame(15, true).contains("38;5;241m"), "no glitch");
        // Monochrome: every colour is one of the terminal's greys.
        for n in 0..FRAMES {
            for code in frame(n, true).split("\x1b[38;5;").skip(1) {
                let code: u8 = code.split('m').next().unwrap().parse().unwrap();
                assert!(code >= 232, "frame {n} uses colour {code}");
            }
        }
        // The name is lowercase, always.
        assert!(last.contains("sesh ") && !last.contains("Sesh") && !last.contains("SESH"));
        assert!(last.contains(sesh_core::VERSION));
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
        play(&mut out, Mode::Off, &pause).unwrap();
        assert!(out.is_empty());
        play(&mut out, Mode::Plain, &pause).unwrap();
        assert_eq!(String::from_utf8(out).unwrap(), frame(FRAMES - 1, false));
        assert_eq!(waits.get(), 0);
        let mut out = Vec::new();
        play(&mut out, Mode::Animated, &pause).unwrap();
        let text = String::from_utf8(out).unwrap();
        assert_eq!(waits.get(), FRAMES - 1);
        // Each frame but the last is drawn over; the last one stays.
        let height = frame(0, false).lines().count();
        assert_eq!(text.matches(&format!("\x1b[{height}A")).count(), FRAMES - 1);
        assert!(text.ends_with(&frame(FRAMES - 1, true)));
    }
}
