//! Where the app's bridge socket and token live.
//!
//! macOS limits Unix socket paths to 104 bytes, and the app-data path is too
//! long, so the bridge uses a short private folder: `/tmp/rdownloader-<uid>`
//! (like tmux). The folder must be owned by the current user with mode 0700;
//! anything else is refused, so another local user can't pre-create it.

use std::io;
use std::path::{Path, PathBuf};

/// Overrides the bridge folder (tests, multiple dev instances).
pub const ENV_BRIDGE_DIR: &str = "RDOWNLOADER_BRIDGE_DIR";

#[must_use]
pub fn bridge_dir() -> PathBuf {
    if let Some(dir) = std::env::var_os(ENV_BRIDGE_DIR) {
        return PathBuf::from(dir);
    }
    default_bridge_dir()
}

#[cfg(unix)]
fn default_bridge_dir() -> PathBuf {
    PathBuf::from(format!("/tmp/rdownloader-{}", nix::unistd::getuid()))
}

#[cfg(not(unix))]
fn default_bridge_dir() -> PathBuf {
    std::env::temp_dir().join("rdownloader")
}

#[must_use]
pub fn socket_path(dir: &Path) -> PathBuf {
    dir.join("bridge.sock")
}

#[must_use]
pub fn token_path(dir: &Path) -> PathBuf {
    dir.join("bridge.token")
}

/// Creates the folder if needed and checks it is private to this user.
#[cfg(unix)]
pub fn ensure_private_dir(dir: &Path) -> io::Result<()> {
    use std::os::unix::fs::{DirBuilderExt, MetadataExt, PermissionsExt};
    match std::fs::symlink_metadata(dir) {
        Err(e) if e.kind() == io::ErrorKind::NotFound => {
            std::fs::DirBuilder::new()
                .mode(0o700)
                .recursive(true)
                .create(dir)?;
        }
        Err(e) => return Err(e),
        Ok(_) => {}
    }
    let meta = std::fs::symlink_metadata(dir)?;
    if !meta.is_dir() || meta.file_type().is_symlink() {
        return Err(io::Error::other(format!(
            "{} is not a directory",
            dir.display()
        )));
    }
    if meta.uid() != nix::unistd::getuid().as_raw() {
        return Err(io::Error::other(format!(
            "{} is owned by another user; refusing to use it",
            dir.display()
        )));
    }
    if meta.mode() & 0o077 != 0 {
        std::fs::set_permissions(dir, std::fs::Permissions::from_mode(0o700))?;
    }
    Ok(())
}

/// Checks the folder without creating it (used by the host).
#[cfg(unix)]
pub fn check_private_dir(dir: &Path) -> io::Result<()> {
    use std::os::unix::fs::MetadataExt;
    let meta = std::fs::symlink_metadata(dir)?;
    if !meta.is_dir() || meta.uid() != nix::unistd::getuid().as_raw() || meta.mode() & 0o077 != 0 {
        return Err(io::Error::other(format!(
            "{} is not a private folder owned by this user",
            dir.display()
        )));
    }
    Ok(())
}

#[cfg(not(unix))]
pub fn ensure_private_dir(dir: &Path) -> io::Result<()> {
    std::fs::create_dir_all(dir)
}

#[cfg(not(unix))]
pub fn check_private_dir(dir: &Path) -> io::Result<()> {
    std::fs::metadata(dir).map(|_| ())
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;
    use std::os::unix::fs::PermissionsExt;

    #[test]
    fn creates_a_0700_folder() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path().join("bridge");
        ensure_private_dir(&dir).unwrap();
        let mode = std::fs::metadata(&dir).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode, 0o700);
        check_private_dir(&dir).unwrap();
    }

    #[test]
    fn tightens_loose_permissions_on_own_folder() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path().join("bridge");
        std::fs::create_dir(&dir).unwrap();
        std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o755)).unwrap();
        assert!(check_private_dir(&dir).is_err());
        ensure_private_dir(&dir).unwrap();
        check_private_dir(&dir).unwrap();
    }

    #[test]
    fn refuses_symlinks() {
        let tmp = tempfile::tempdir().unwrap();
        let real = tmp.path().join("real");
        std::fs::create_dir(&real).unwrap();
        let link = tmp.path().join("link");
        std::os::unix::fs::symlink(&real, &link).unwrap();
        assert!(ensure_private_dir(&link).is_err());
    }

    #[test]
    fn default_path_is_short_enough_for_a_socket() {
        let path = socket_path(&default_bridge_dir());
        assert!(path.as_os_str().len() < 100, "{}", path.display());
    }
}
