//! Locating `yt-dlp` and `ffmpeg`. macOS apps launched from Finder get a
//! minimal `PATH`, so Homebrew folders are checked explicitly.

use std::path::{Path, PathBuf};

const EXTRA_DIRS: &[&str] = &["/opt/homebrew/bin", "/usr/local/bin", "/usr/bin"];

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Tools {
    pub ytdlp: PathBuf,
    /// Needed to merge separate video/audio streams and convert audio.
    pub ffmpeg: Option<PathBuf>,
}

/// Finds a program: explicit path → environment override → `PATH` → Homebrew.
pub fn locate(name: &str, explicit: Option<&Path>, env_override: &str) -> Option<PathBuf> {
    if let Some(path) = explicit
        .map(Path::to_path_buf)
        .or_else(|| std::env::var_os(env_override).map(PathBuf::from))
    {
        return is_executable(&path).then_some(path);
    }
    let exe = if cfg!(windows) {
        format!("{name}.exe")
    } else {
        name.to_owned()
    };
    std::env::var_os("PATH")
        .map_or_else(Vec::new, |p| std::env::split_paths(&p).collect())
        .into_iter()
        .chain(EXTRA_DIRS.iter().map(PathBuf::from))
        .map(|dir| dir.join(&exe))
        .find(|candidate| is_executable(candidate))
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
    fn explicit_missing_path_is_none() {
        assert_eq!(
            locate("yt-dlp", Some(Path::new("/nope/yt-dlp")), "RD_TEST_UNSET"),
            None
        );
    }
}
