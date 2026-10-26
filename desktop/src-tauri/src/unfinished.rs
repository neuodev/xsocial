//! The run this desktop has under way, noted in a file of the app's data folder (`run`, holding
//! its id) from the moment the API starts it until the API ends it. A run cut off without ending
//! (the app crashed or was forced to quit, the computer lost power) is still noted at the next
//! launch, which ends it (monitor.rs, `recover`) rather than leave the org's one run held until
//! its lease runs out.
//!
//! ```text
//! start_run → mark("r1")   … checks …   finish_run → clear()
//!                     ✗ crash: "r1" stays → next launch: finish_run("r1") → clear()
//! ```

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

/// Where the run under way is noted.
pub struct Unfinished {
    path: PathBuf,
}

impl Unfinished {
    /// The note in `folder`, the app's data folder.
    pub fn in_folder(folder: &Path) -> Self {
        Self {
            path: folder.join("run"),
        }
    }

    /// A note in a folder of its own under the system's temporary one, for a test.
    #[cfg(test)]
    pub fn temporary() -> Self {
        let folder = std::env::temp_dir().join(format!("xsocial-run-{}", uuid::Uuid::new_v4()));
        fs::create_dir_all(&folder).expect("a temporary folder is made");
        Self::in_folder(&folder)
    }

    /// Notes `run` as under way, over any run noted before.
    pub fn mark(&self, run: &str) -> io::Result<()> {
        fs::write(&self.path, run)
    }

    /// The run noted as under way; `None` when none is, or the note can't be read.
    pub fn get(&self) -> Option<String> {
        let noted = fs::read_to_string(&self.path).ok()?;
        let run = noted.trim();
        (!run.is_empty()).then(|| run.to_string())
    }

    /// Forgets the run noted, once it ended; nothing to do when none is.
    pub fn clear(&self) -> io::Result<()> {
        match fs::remove_file(&self.path) {
            Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(()),
            done => done,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn notes_a_run_until_it_is_cleared() {
        let unfinished = Unfinished::temporary();

        assert_eq!(unfinished.get(), None, "none yet");
        unfinished.mark("r1").unwrap();
        assert_eq!(unfinished.get().as_deref(), Some("r1"));
        unfinished.mark("r2").unwrap();
        assert_eq!(unfinished.get().as_deref(), Some("r2"), "the latest");
        unfinished.clear().unwrap();
        assert_eq!(unfinished.get(), None);
        assert!(unfinished.clear().is_ok(), "clearing none is fine");
    }

    #[test]
    fn reads_a_blank_note_as_none() {
        let unfinished = Unfinished::temporary();

        fs::write(&unfinished.path, " \n").unwrap();

        assert_eq!(unfinished.get(), None);
    }
}
