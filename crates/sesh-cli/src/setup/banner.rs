//! The banner `sesh setup` opens with (specs/048 FR-012): an nfo-style
//! scene, a night sky over a house, with the name fading in. Drawn only
//! on a terminal; animated and coloured only where the terminal takes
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

/// The scene's width inside its border, and its rows.
const WIDTH: usize = 66;
const ROWS: usize = 10;
// With its border it fits a terminal of 72 columns (FR-012).
const _: () = assert!(WIDTH + 2 <= 72);
/// The frames of the animation; the last is the still picture.
pub const FRAMES: usize = 18;
const FRAME_TIME: Duration = Duration::from_millis(70);

#[derive(Clone, Copy, PartialEq, Eq)]
enum Style {
    None,
    Border,
    Star,
    /// The name, coloured by its column.
    Name(usize),
    House,
    Lit,
    Text,
    Dots,
}

type Cell = (char, Style);

const NAME: [&str; 5] = [
    " █████    ████    █████   ██     ",
    "██       ██  ██  ██       ██     ",
    " ████    ██████   ████    █████  ",
    "    ██   ██           ██  ██  ██ ",
    "█████     █████  █████    ██  ██ ",
];
const NAME_AT: (usize, usize) = (3, 4);

const HOUSE: [&str; 5] = [
    "   ╱╲",
    "  ╱  ╲",
    " ╱ ■■ ╲__________",
    " │         ■  ■  │",
    " │  ∩      ■  ■  │",
];
const HOUSE_AT: (usize, usize) = (4, 44);
const HOUSE_WIDTH: usize = 18;

/// How solid the name is: it fades in from the left.
const SHADES: [char; 5] = [' ', '░', '▒', '▓', '█'];
/// A star's glyphs as it twinkles.
const TWINKLE: [char; 6] = ['.', '·', '*', '+', '·', ' '];

fn scene(frame: usize) -> Vec<Vec<Cell>> {
    let last = frame + 1 >= FRAMES;
    let mut grid = vec![vec![(' ', Style::None); WIDTH]; ROWS];
    // The sky: the same stars every time, from a small generator.
    let mut seed: u32 = 0x5e5a;
    let mut next = |n: usize| {
        seed = seed.wrapping_mul(1_103_515_245).wrapping_add(12_345);
        ((seed >> 16) as usize) % n
    };
    for _ in 0..90 {
        let (r, c, phase) = (next(ROWS - 1), next(WIDTH), next(TWINKLE.len()));
        let in_name = (NAME_AT.0..NAME_AT.0 + NAME.len()).contains(&r) && c < 40;
        let in_house = r >= HOUSE_AT.0 && c >= HOUSE_AT.1 - 1;
        if !in_name && !in_house {
            let glyph = TWINKLE[(frame / 2 + phase) % TWINKLE.len()];
            grid[r][c] = (glyph, Style::Star);
        }
    }
    // A shooting star crosses the top of the sky while the name fades in.
    if (2..12).contains(&frame) {
        let head = WIDTH - 6 - (frame - 2) * 6;
        for (k, ch) in "*--".chars().enumerate() {
            grid[(frame - 2) / 4][head + k] = (ch, Style::Lit);
        }
    }
    for (i, row) in NAME.iter().enumerate() {
        for (j, ch) in row.chars().enumerate() {
            if ch != ' ' {
                let shade = if last {
                    4
                } else {
                    ((frame * 4).saturating_sub(j) / 3).min(4)
                };
                grid[NAME_AT.0 + i][NAME_AT.1 + j] = (SHADES[shade], Style::Name(j));
            }
        }
    }
    let mut window = 0;
    for (i, row) in HOUSE.iter().enumerate() {
        for (j, ch) in row.chars().enumerate() {
            let style = if ch == '■' {
                window += 1;
                // The lights come on one after another, late in the scene.
                if last || frame >= 8 + window {
                    Style::Lit
                } else {
                    Style::House
                }
            } else {
                Style::House
            };
            if ch != ' ' {
                grid[HOUSE_AT.0 + i][HOUSE_AT.1 + j] = (ch, style);
            }
        }
    }
    debug_assert!(HOUSE.iter().all(|r| r.chars().count() <= HOUSE_WIDTH));
    for cell in &mut grid[ROWS - 1] {
        *cell = ('─', Style::House);
    }
    grid
}

/// An nfo's line: a label, a leader of dots, a value.
fn leader(label: &str, value: &str) -> Vec<Cell> {
    let dots = WIDTH - 4 - label.chars().count() - value.chars().count() - 2;
    let mut out: Vec<Cell> = vec![(' ', Style::None); 2];
    out.extend(label.chars().map(|c| (c, Style::Text)));
    out.push((' ', Style::None));
    out.extend(std::iter::repeat_n(('.', Style::Dots), dots));
    out.push((' ', Style::None));
    out.extend(value.chars().map(|c| (c, Style::Text)));
    out.extend([(' ', Style::None); 2]);
    out
}

fn rows(frame: usize) -> Vec<Vec<Cell>> {
    let rule = |l: char, r: char| -> Vec<Cell> {
        let mut out = vec![(l, Style::Border)];
        out.extend(std::iter::repeat_n(('═', Style::Border), WIDTH));
        out.push((r, Style::Border));
        out
    };
    let boxed = |inner: Vec<Cell>| -> Vec<Cell> {
        let mut out = vec![('║', Style::Border)];
        out.extend(inner);
        out.push(('║', Style::Border));
        out
    };
    let version = format!("{} setup", sesh_core::VERSION);
    let mut out = vec![rule('╔', '╗')];
    out.extend(scene(frame).into_iter().map(boxed));
    out.push(rule('╠', '╣'));
    for (label, value) in [
        ("sesh", version.as_str()),
        ("for", "one household"),
        ("the way out", "one gateway"),
        ("side effects", "on a person's yes"),
        ("secrets an agent holds", "none"),
    ] {
        out.push(boxed(leader(label, value)));
    }
    out.push(rule('╚', '╝'));
    out
}

/// The name's colours, left to right (256-colour codes).
const NAME_COLOURS: [u8; 8] = [51, 45, 39, 33, 63, 99, 135, 171];

fn colour(style: Style) -> Option<String> {
    let code = match style {
        Style::None => return None,
        Style::Border => 240,
        Style::Star => 250,
        Style::Name(col) => {
            NAME_COLOURS[(col * NAME_COLOURS.len() / 33).min(NAME_COLOURS.len() - 1)]
        }
        Style::House => 244,
        Style::Lit => 220,
        Style::Text => 252,
        Style::Dots => 238,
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
                assert_eq!(line.chars().count(), WIDTH + 2, "frame {n}: {line}");
            }
            assert!(!text.contains('\x1b'), "plain frame {n} holds an escape");
            // In colour it is the same picture.
            assert_eq!(stripped(&frame(n, true)), text, "frame {n}");
        }
    }

    #[test]
    fn the_name_fades_in_and_the_lights_come_on() {
        let first = frame(0, false);
        let last = frame(FRAMES - 1, false);
        assert!(!first.contains('█'), "{first}");
        let solid: usize = NAME.iter().map(|r| r.matches('█').count()).sum();
        assert_eq!(last.matches('█').count(), solid);
        for shade in ['░', '▒', '▓'] {
            assert!(!last.contains(shade), "the still picture is solid");
        }
        assert!(
            !frame(0, true).contains("38;5;220m"),
            "a window is lit at once"
        );
        assert!(frame(FRAMES - 1, true).contains("38;5;220m"));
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
