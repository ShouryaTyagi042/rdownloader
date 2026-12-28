//! Locating the `aria2c` executable.
//!
//! macOS apps launched from Finder get a minimal `PATH`
//! (`/usr/bin:/bin:/usr/sbin:/sbin`), so Homebrew locations are checked
//! explicitly after `PATH`.

use std::path::{Path, PathBuf};

/// Environment variable that overrides the lookup (useful for tests and
/// unusual installs).
pub const ENV_OVERRIDE: &str = "RDOWNLOADER_ARIA2C";

const EXECUTABLE: &str = if cfg!(windows) {
    "aria2c.exe"
} else {
    "aria2c"
};
const EXTRA_DIRS: &[&str] = &["/opt/homebrew/bin", "/usr/local/bin", "/usr/bin"];

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum LocateError {
    #[error("aria2c was not found at {0}")]
    NotAtPath(PathBuf),
    #[error(
        "aria2c was not found on PATH or in Homebrew's folders. Install it with `brew install aria2`."
    )]
    NotInstalled,
}

/// Resolves the aria2c binary: explicit path → `RDOWNLOADER_ARIA2C` → `PATH`
/// → Homebrew/system folders.
pub fn locate(explicit: Option<&Path>) -> Result<PathBuf, LocateError> {
    let override_path = explicit
        .map(Path::to_path_buf)
        .or_else(|| std::env::var_os(ENV_OVERRIDE).map(PathBuf::from));
    if let Some(path) = override_path {
        return if is_executable(&path) {
            Ok(path)
        } else {
            Err(LocateError::NotAtPath(path))
        };
    }
    let path_dirs: Vec<PathBuf> =
        std::env::var_os("PATH").map_or_else(Vec::new, |p| std::env::split_paths(&p).collect());
    path_dirs
        .into_iter()
        .chain(EXTRA_DIRS.iter().map(PathBuf::from))
        .map(|dir| dir.join(EXECUTABLE))
        .find(|candidate| is_executable(candidate))
        .ok_or(LocateError::NotInstalled)
}

fn is_executable(path: &Path) -> bool {
    let Ok(meta) = std::fs::metadata(path) else {
        return false;
    };
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        meta.is_file() && meta.permissions().mode() & 0o111 != 0
    }
    #[cfg(not(unix))]
    {
        meta.is_file()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn explicit_missing_path_is_an_error() {
        let err = locate(Some(Path::new("/definitely/not/aria2c"))).unwrap_err();
        assert!(matches!(err, LocateError::NotAtPath(_)));
    }

    #[cfg(unix)]
    #[test]
    fn explicit_non_executable_file_is_rejected() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("aria2c");
        std::fs::write(&file, b"").unwrap();
        assert!(locate(Some(&file)).is_err());
    }
}
