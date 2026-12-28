//! Cleanup of partial files left behind by a cancelled download.

use std::path::Path;

use crate::repository::DownloadRecord;

/// Deletes the partial file and aria2's `.aria2` control file of a cancelled
/// download. Only touches a path the engine reported, and only if it sits
/// directly inside the download's destination folder.
pub(super) async fn remove_partial(record: &DownloadRecord) {
    let Some(path) = record.file_path.clone() else {
        return;
    };
    let destination = record.destination_dir.clone();
    let id = record.id;
    let result = tokio::task::spawn_blocking(move || remove_if_inside(&path, &destination)).await;
    match result {
        Ok(Ok(removed)) if removed > 0 => tracing::info!(%id, removed, "partial files removed"),
        Ok(Ok(_)) => {}
        Ok(Err(e)) => tracing::warn!(%id, error = %e, "could not remove partial files"),
        Err(e) => tracing::warn!(%id, error = %e, "partial file cleanup panicked"),
    }
}

fn remove_if_inside(path: &Path, destination: &Path) -> std::io::Result<u32> {
    let Some(parent) = path.parent() else {
        return Ok(0);
    };
    let (Ok(parent), Ok(destination)) = (parent.canonicalize(), destination.canonicalize()) else {
        return Ok(0);
    };
    if parent != destination {
        return Err(std::io::Error::other(format!(
            "refusing to delete {}: outside the destination folder",
            path.display()
        )));
    }
    let mut control = path.as_os_str().to_owned();
    control.push(".aria2");
    let mut removed = 0;
    for candidate in [path.to_path_buf(), control.into()] {
        match std::fs::remove_file(&candidate) {
            Ok(()) => removed += 1,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
            Err(e) => return Err(e),
        }
    }
    Ok(removed)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn removes_file_and_control_file_inside_destination() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("a.bin");
        std::fs::write(&file, b"x").unwrap();
        std::fs::write(dir.path().join("a.bin.aria2"), b"x").unwrap();

        assert_eq!(remove_if_inside(&file, dir.path()).unwrap(), 2);
        assert!(!file.exists());
    }

    #[test]
    fn refuses_paths_outside_destination() {
        let dest = tempfile::tempdir().unwrap();
        let other = tempfile::tempdir().unwrap();
        let file = other.path().join("keep.bin");
        std::fs::write(&file, b"x").unwrap();

        assert!(remove_if_inside(&file, dest.path()).is_err());
        assert!(file.exists());
    }

    #[test]
    fn missing_files_are_fine() {
        let dir = tempfile::tempdir().unwrap();
        assert_eq!(
            remove_if_inside(&dir.path().join("nope"), dir.path()).unwrap(),
            0
        );
    }
}
