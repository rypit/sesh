//! The adopted tools the converter runs (Poppler, Tesseract, ExifTool,
//! libheif), each with a deadline, its output capped, in the request's
//! own scratch directory. A tool past its deadline is killed.

use crate::Refused;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

/// The most of a tool's output read.
pub const MAX_OUT: usize = 32 << 20;

/// What a tool printed, and whether it ended well.
pub struct Ran {
    pub ok: bool,
    pub out: Vec<u8>,
}

/// Runs `program` with `args` in `dir`, killed past `secs`.
pub fn run(program: &str, args: &[&str], dir: &Path, secs: u64) -> Result<Ran, Refused> {
    let mut child = Command::new(program)
        .args(args)
        .current_dir(dir)
        .env_clear()
        .env("PATH", "/usr/bin:/bin")
        .env("HOME", dir)
        .env("OMP_THREAD_LIMIT", "1")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|_| Refused::Unreadable)?;
    let mut stdout = child.stdout.take().ok_or(Refused::Unreadable)?;
    // Read on a thread, so a tool that fills its pipe still ends.
    let reader = std::thread::spawn(move || {
        let mut out = Vec::new();
        let _ = (&mut stdout).take(MAX_OUT as u64).read_to_end(&mut out);
        out
    });
    let deadline = Instant::now() + Duration::from_secs(secs);
    let status = loop {
        match child.try_wait() {
            Ok(Some(s)) => break Some(s),
            Ok(None) if Instant::now() >= deadline => {
                let _ = child.kill();
                let _ = child.wait();
                break None;
            }
            Ok(None) => std::thread::sleep(Duration::from_millis(20)),
            Err(_) => break None,
        }
    };
    let out = reader.join().unwrap_or_default();
    match status {
        Some(s) => Ok(Ran {
            ok: s.success(),
            out,
        }),
        None => Err(Refused::TooSlow),
    }
}

/// A fresh scratch directory for one request, removed when dropped.
pub struct Scratch {
    pub dir: PathBuf,
}

impl Scratch {
    pub fn new(base: &Path) -> Result<Scratch, Refused> {
        let mut name = [0u8; 12];
        let mut f = std::fs::File::open("/dev/urandom").map_err(|_| Refused::Unreadable)?;
        f.read_exact(&mut name).map_err(|_| Refused::Unreadable)?;
        let hex: String = name.iter().map(|b| format!("{b:02x}")).collect();
        let dir = base.join(format!("job-{hex}"));
        std::fs::create_dir(&dir).map_err(|_| Refused::Unreadable)?;
        Ok(Scratch { dir })
    }

    /// Writes `bytes` to `name` in the directory.
    pub fn put(&self, name: &str, bytes: &[u8]) -> Result<PathBuf, Refused> {
        let p = self.dir.join(name);
        std::fs::write(&p, bytes).map_err(|_| Refused::Unreadable)?;
        Ok(p)
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}
