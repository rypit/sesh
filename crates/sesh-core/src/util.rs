//! Small helpers shared by the gateway and the CLI: one copy each.

use anyhow::{Result, anyhow};
use sha2::{Digest, Sha256};
use std::path::Path;
use std::sync::{Mutex, MutexGuard, PoisonError};

/// Locks a mutex even if a thread panicked while holding it. The data a
/// panicking thread left is still used: the gateway's maps stay valid
/// between statements, and one panicked request must not make every
/// later request on the same state panic too.
pub trait Locked<T> {
    fn locked(&self) -> MutexGuard<'_, T>;
}

impl<T> Locked<T> for Mutex<T> {
    fn locked(&self) -> MutexGuard<'_, T> {
        self.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

/// `s` cut to at most `max` bytes on a character boundary, with `marker`
/// appended when it was cut.
pub fn truncate(s: &str, max: usize, marker: &str) -> String {
    if s.len() <= max {
        return s.to_string();
    }
    let mut end = max;
    while !s.is_char_boundary(end) {
        end -= 1;
    }
    format!("{}{marker}", &s[..end])
}

/// Lowercase hex.
pub fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

/// The SHA-256 of `bytes`, as lowercase hex.
pub fn sha256_hex(bytes: &[u8]) -> String {
    hex(&Sha256::digest(bytes))
}

/// `n` bytes from the operating system's random source.
pub fn random_bytes(n: usize) -> Result<Vec<u8>> {
    let mut b = vec![0u8; n];
    getrandom::fill(&mut b).map_err(|e| anyhow!("OS random source failed: {e}"))?;
    Ok(b)
}

/// `n` random bytes as lowercase hex.
pub fn random_hex(n: usize) -> Result<String> {
    Ok(hex(&random_bytes(n)?))
}

/// Writes `text` to `path` atomically (a temporary file, then a rename),
/// creating the parent directory and setting `mode` on Unix.
pub fn write_atomic(path: &Path, text: &str, mode: u32) -> Result<()> {
    if let Some(p) = path.parent() {
        std::fs::create_dir_all(p)?;
    }
    let tmp = path.with_extension("tmp");
    std::fs::write(&tmp, text)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&tmp, std::fs::Permissions::from_mode(mode))?;
    }
    #[cfg(not(unix))]
    let _ = mode;
    std::fs::rename(&tmp, path)?;
    Ok(())
}

/// [`write_atomic`], only when the file's content differs; whether it wrote.
pub fn write_if_changed(path: &Path, text: &str, mode: u32) -> Result<bool> {
    if std::fs::read_to_string(path).ok().as_deref() == Some(text) {
        return Ok(false);
    }
    write_atomic(path, text, mode)?;
    Ok(true)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_poisoned_lock_still_locks() {
        let m = std::sync::Arc::new(Mutex::new(1));
        let m2 = m.clone();
        let _ = std::thread::spawn(move || {
            let _g = m2.lock().unwrap();
            panic!("poison it");
        })
        .join();
        assert!(m.lock().is_err(), "poisoned");
        *m.locked() += 1;
        assert_eq!(*m.locked(), 2);
    }

    #[test]
    fn truncation_keeps_whole_characters() {
        assert_eq!(truncate("short", 10, "…"), "short");
        assert_eq!(truncate("abcdef", 3, "…"), "abc…");
        // "é" is two bytes: a cut inside it backs off to before it.
        assert_eq!(truncate("aé", 2, "…"), "a…");
        assert_eq!(truncate("ééé", 5, " [cut]"), "éé [cut]");
    }

    #[test]
    fn hex_hashes_and_randomness() {
        assert_eq!(hex(&[0, 255, 16]), "00ff10");
        assert_eq!(
            sha256_hex(b"abc"),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
        let a = random_hex(16).unwrap();
        assert_eq!(a.len(), 32);
        assert_ne!(a, random_hex(16).unwrap());
    }

    #[test]
    fn atomic_writes_set_the_mode_and_leave_no_temporary() {
        let d = std::env::temp_dir().join(format!("sesh-util-{}", std::process::id()));
        let p = d.join("sub").join("f.txt");
        write_atomic(&p, "one", 0o600).unwrap();
        write_atomic(&p, "two", 0o600).unwrap();
        assert_eq!(std::fs::read_to_string(&p).unwrap(), "two");
        assert!(!p.with_extension("tmp").exists());
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = std::fs::metadata(&p).unwrap().permissions().mode();
            assert_eq!(mode & 0o777, 0o600);
        }
        std::fs::remove_dir_all(&d).unwrap();
    }
}

/// A name as part of an environment variable: upper-cased, `-` as `_`
/// (an agent's or a user's name).
pub fn env_part(name: &str) -> String {
    name.to_ascii_uppercase().replace('-', "_")
}

/// The gateway's environment variable for an agent runtime's API key
/// (specs/022 research R3): the gateway starts scheduled runs with it.
pub fn runtime_key_env(agent: &str) -> String {
    format!("SESH_RUNTIME_KEY_{}", env_part(agent))
}

/// The gateway's environment variable for a person's Open WebUI chat key
/// (specs/022, ADR 0029): the gateway posts into that person's chats
/// with it.
pub fn chat_key_env(owner: &str) -> String {
    format!("SESH_CHAT_KEY_{}", env_part(owner))
}

#[cfg(test)]
mod env_tests {
    use super::*;

    #[test]
    fn env_names_follow_the_agents_and_the_owners_names() {
        assert_eq!(env_part("ana-bot"), "ANA_BOT");
        assert_eq!(runtime_key_env("ana-bot"), "SESH_RUNTIME_KEY_ANA_BOT");
        assert_eq!(chat_key_env("ana"), "SESH_CHAT_KEY_ANA");
    }
}
