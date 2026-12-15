//! `time-machine` (specs/082 FR-005; threat model F14): the data folder
//! holds `secrets.env`, every secret unencrypted, so a machine backup of
//! it is a copy of every secret. Backups sesh makes are encrypted
//! (specs/073); Time Machine's are only if its disk is. Read-only.

use super::*;
use crate::host::time_machine::TimeMachine;
use std::path::Path;

/// The data folder, and the seam that says whether Time Machine leaves it
/// out.
#[derive(Clone, Copy)]
pub struct Folder<'a> {
    pub dir: &'a Path,
    pub time_machine: &'a dyn TimeMachine,
}

const ID: &str = "time-machine";

pub(super) fn time_machine_check(folder: Folder<'_>) -> Check {
    let dir = folder.dir.display();
    match folder.time_machine.excluded(folder.dir) {
        Some(true) => Check::pass(ID, "Time Machine leaves the data folder out"),
        Some(false) => Check::warn(
            ID,
            format!(
                "Time Machine backs up the data folder ({dir}), and with it secrets.env's every secret, unencrypted unless its disk is"
            ),
            format!("run `tmutil addexclusion \"{dir}\"`, or encrypt the Time Machine disk"),
        ),
        None => Check::pass(
            ID,
            "skipped: no Time Machine here (not macOS, or no tmutil answer)",
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::host::fake::FakeTimeMachine;

    fn check(answer: Option<bool>) -> Check {
        time_machine_check(Folder {
            dir: Path::new("/Users/ana/sesh data"),
            time_machine: &FakeTimeMachine(answer),
        })
    }

    #[test]
    fn warns_when_time_machine_backs_up_the_data_folder() {
        let c = check(Some(false));
        assert_eq!(c.status, Status::Warn);
        assert_eq!(c.id, "time-machine");
        assert!(c.detail.contains("/Users/ana/sesh data"), "{}", c.detail);
        assert!(c.detail.contains("secrets.env"), "{}", c.detail);
        assert_eq!(
            c.fix.as_deref(),
            Some(
                "run `tmutil addexclusion \"/Users/ana/sesh data\"`, or encrypt the Time Machine disk"
            )
        );
    }

    #[test]
    fn passes_when_excluded_and_skips_without_time_machine() {
        let c = check(Some(true));
        assert_eq!(c.status, Status::Pass);
        assert!(
            c.detail.contains("leaves the data folder out"),
            "{}",
            c.detail
        );
        let c = check(None);
        assert_eq!(c.status, Status::Pass, "skipped, never failed");
        assert!(c.detail.contains("skipped"), "{}", c.detail);
        assert!(c.fix.is_none());
    }
}
