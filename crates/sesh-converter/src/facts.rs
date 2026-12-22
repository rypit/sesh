//! A fixed set of facts from inside a file, by ExifTool with a fixed
//! tag list (specs/106 FR-007): no maker notes, comments or other free
//! text. The gateway types each again and drops what fails.

use crate::tools::{self, Scratch};
use serde_json::{Map, Value, json};

const TAGS: [&str; 14] = [
    "-EXIF:DateTimeOriginal",
    "-EXIF:OffsetTimeOriginal",
    "-XMP:DateTimeOriginal",
    "-CreateDate",
    "-Make",
    "-Model",
    "-ImageWidth",
    "-ImageHeight",
    "-Composite:GPSLatitude",
    "-Composite:GPSLongitude",
    "-PDF:Author",
    "-XMP:Creator",
    "-FlashPix:Author",
    "-Creator",
];

/// EXIF's `YYYY:MM:DD HH:MM:SS[±HH:MM]` as `YYYY-MM-DDTHH:MM:SS`, and the
/// zone when it has one.
pub fn time(s: &str) -> Option<(String, Option<String>)> {
    let s = s.trim();
    let b = s.as_bytes();
    if b.len() < 19 {
        return None;
    }
    let digits = |r: std::ops::Range<usize>| b[r].iter().all(u8::is_ascii_digit);
    if !(digits(0..4) && digits(5..7) && digits(8..10) && digits(11..13) && digits(14..16))
        || !digits(17..19)
    {
        return None;
    }
    let t = format!(
        "{}-{}-{}T{}:{}:{}",
        &s[0..4],
        &s[5..7],
        &s[8..10],
        &s[11..13],
        &s[14..16],
        &s[17..19]
    );
    if &s[0..4] == "0000" {
        return None;
    }
    let rest = s[19..].trim_start_matches(|c: char| c == '.' || c.is_ascii_digit());
    Some((t, zone(rest)))
}

/// `±HH:MM`, or `Z` as `+00:00`.
pub fn zone(s: &str) -> Option<String> {
    let s = s.trim();
    if s == "Z" {
        return Some("+00:00".into());
    }
    let b = s.as_bytes();
    (b.len() == 6
        && (b[0] == b'+' || b[0] == b'-')
        && b[1..3].iter().all(u8::is_ascii_digit)
        && b[3] == b':'
        && b[4..6].iter().all(u8::is_ascii_digit))
    .then(|| s.to_string())
}

fn short(v: Option<&Value>) -> Option<String> {
    let s = match v? {
        Value::String(s) => s.clone(),
        Value::Number(n) => n.to_string(),
        Value::Array(a) => a
            .iter()
            .filter_map(|x| x.as_str())
            .collect::<Vec<_>>()
            .join(", "),
        _ => return None,
    };
    let s: String = s
        .chars()
        .filter(|c| !c.is_control())
        .take(120)
        .collect::<String>()
        .trim()
        .to_string();
    (!s.is_empty()).then_some(s)
}

/// The facts of the file at `path`, as the contract names them; none
/// when ExifTool can't read it.
pub fn of(path: &str, is_pdf: bool, scratch: &Scratch) -> Value {
    let mut args: Vec<&str> = vec!["-json", "-n", "-q", "-q"];
    args.extend(TAGS);
    args.push(path);
    let Ok(ran) = tools::run("exiftool", &args, &scratch.dir, 30) else {
        return json!({});
    };
    let v: Value = serde_json::from_slice(&ran.out).unwrap_or(Value::Null);
    let Some(t) = v.get(0).and_then(Value::as_object) else {
        return json!({});
    };
    facts(t, is_pdf)
}

/// The contract's facts from ExifTool's tags.
pub fn facts(t: &Map<String, Value>, is_pdf: bool) -> Value {
    let mut out = Map::new();
    let taken = t
        .get("DateTimeOriginal")
        .and_then(Value::as_str)
        .and_then(time);
    if let Some((when, z)) = taken {
        out.insert("taken".into(), json!(when));
        let zone = t
            .get("OffsetTimeOriginal")
            .and_then(Value::as_str)
            .and_then(zone)
            .or(z);
        if let Some(z) = zone {
            out.insert("zone".into(), json!(z));
        }
    }
    if let Some((when, z)) = t.get("CreateDate").and_then(Value::as_str).and_then(time) {
        out.insert("created".into(), json!(when));
        if let Some(z) = z {
            out.insert("created_zone".into(), json!(z));
        }
    }
    let camera = [short(t.get("Make")), short(t.get("Model"))]
        .into_iter()
        .flatten()
        .collect::<Vec<_>>()
        .join(" ");
    if !camera.is_empty() {
        out.insert(
            "camera".into(),
            json!(camera.chars().take(120).collect::<String>()),
        );
    }
    for (from, to) in [("ImageWidth", "width"), ("ImageHeight", "height")] {
        if let Some(n) = t
            .get(from)
            .and_then(Value::as_u64)
            .filter(|n| *n < 1_000_000)
        {
            out.insert(to.into(), json!(n));
        }
    }
    let lat = t
        .get("GPSLatitude")
        .and_then(Value::as_f64)
        .filter(|x| x.abs() <= 90.0);
    let lon = t
        .get("GPSLongitude")
        .and_then(Value::as_f64)
        .filter(|x| x.abs() <= 180.0);
    if let (Some(lat), Some(lon)) = (lat, lon) {
        out.insert("lat".into(), json!(lat));
        out.insert("lon".into(), json!(lon));
    }
    // A PDF's Creator is the program that made it; its Author is who.
    let author = if is_pdf {
        short(t.get("Author"))
    } else {
        short(t.get("Creator")).or_else(|| short(t.get("Author")))
    };
    if let Some(a) = author {
        out.insert("author".into(), json!(a));
    }
    Value::Object(out)
}

/// The picture at `path` without its location, written to `out`; whether
/// it worked and nothing of a location is left.
pub fn strip(path: &str, out: &str, scratch: &Scratch) -> bool {
    let Ok(ran) = tools::run(
        "exiftool",
        &[
            "-q",
            "-q",
            "-gps:all=",
            "-xmp:geotag=",
            "-xmp-exif:all=",
            "-o",
            out,
            path,
        ],
        &scratch.dir,
        30,
    ) else {
        return false;
    };
    if !ran.ok {
        return false;
    }
    let Ok(check) = tools::run(
        "exiftool",
        &[
            "-json",
            "-n",
            "-q",
            "-q",
            "-Composite:GPSLatitude",
            "-GPS:all",
            out,
        ],
        &scratch.dir,
        30,
    ) else {
        return false;
    };
    let v: Value = serde_json::from_slice(&check.out).unwrap_or(Value::Null);
    v.get(0)
        .and_then(Value::as_object)
        .is_some_and(|o| !o.keys().any(|k| k.starts_with("GPS")))
}
