//! Detects an unclean shutdown (crash, force quit, power loss): a marker
//! file is written at startup and removed on a clean exit. Finding it at
//! the next start means the last session didn't end properly.

use std::path::{Path, PathBuf};

const MARKER: &str = "session.lock";

#[derive(Debug)]
pub struct SessionMarker {
    path: PathBuf,
}

impl SessionMarker {
    /// Starts a session in `dir`. Returns the marker and whether the
    /// previous session ended uncleanly.
    pub fn begin(dir: &Path) -> std::io::Result<(Self, bool)> {
        std::fs::create_dir_all(dir)?;
        let path = dir.join(MARKER);
        let unclean = path.exists();
        std::fs::write(&path, format!("pid={}\n", std::process::id()))?;
        Ok((Self { path }, unclean))
    }

    /// Marks a clean shutdown.
    pub fn end(self) {
        if let Err(e) = std::fs::remove_file(&self.path) {
            tracing::warn!(error = %e, "could not remove the session marker");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detects_a_session_that_never_ended() {
        let dir = tempfile::tempdir().unwrap();
        let (m, unclean) = SessionMarker::begin(dir.path()).unwrap();
        assert!(!unclean);
        m.end();
        let (_crashed, unclean) = SessionMarker::begin(dir.path()).unwrap();
        assert!(!unclean);
        // `_crashed` is dropped without `end()`: like a crash.
        let (m, unclean) = SessionMarker::begin(dir.path()).unwrap();
        assert!(unclean);
        m.end();
    }
}
