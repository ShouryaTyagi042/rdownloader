//! Moving finished files into their category's folder. Never overwrites:
//! a clash gets " (1)", " (2)"… Subtitles saved next to a media file move
//! with it.

use std::path::{Path, PathBuf};

const SIDECARS: &[&str] = &["vtt", "srt", "ass", "ssa", "lrc", "ttml"];

/// Moves `file` into `dir` (created if needed) and returns the new path.
/// Returns the original path if it is already in `dir`.
pub async fn move_into(file: &Path, dir: &Path) -> std::io::Result<PathBuf> {
    if file.parent() == Some(dir) {
        return Ok(file.to_path_buf());
    }
    tokio::fs::create_dir_all(dir).await?;
    let name = file
        .file_name()
        .ok_or_else(|| std::io::Error::other("file has no name"))?;
    let target = unique(&dir.join(name)).await;
    move_file(file, &target).await?;
    move_sidecars(file, &target).await;
    Ok(target)
}

async fn unique(path: &Path) -> PathBuf {
    if !exists(path).await {
        return path.to_path_buf();
    }
    let stem = path
        .file_stem()
        .map_or_default(|s| s.to_string_lossy().into_owned());
    let ext = path
        .extension()
        .map_or_default(|e| format!(".{}", e.to_string_lossy()));
    for n in 1..10_000 {
        let candidate = path.with_file_name(format!("{stem} ({n}){ext}"));
        if !exists(&candidate).await {
            return candidate;
        }
    }
    path.with_file_name(format!("{stem} ({}){ext}", uuid::Uuid::new_v4()))
}

async fn exists(path: &Path) -> bool {
    tokio::fs::try_exists(path).await.unwrap_or(true)
}

/// Rename, or copy and delete across volumes.
async fn move_file(from: &Path, to: &Path) -> std::io::Result<()> {
    if tokio::fs::rename(from, to).await.is_ok() {
        return Ok(());
    }
    tokio::fs::copy(from, to).await?;
    if let Err(e) = tokio::fs::remove_file(from).await {
        let _ = tokio::fs::remove_file(to).await;
        return Err(e);
    }
    Ok(())
}

/// `Movie.en.vtt` follows `Movie.mp4` (renamed alongside if needed).
async fn move_sidecars(old: &Path, new: &Path) {
    let (Some(dir), Some(old_stem), Some(new_stem)) = (
        old.parent(),
        old.file_stem().map(|s| s.to_string_lossy().into_owned()),
        new.file_stem().map(|s| s.to_string_lossy().into_owned()),
    ) else {
        return;
    };
    let Ok(mut entries) = tokio::fs::read_dir(dir).await else {
        return;
    };
    let prefix = format!("{old_stem}.");
    while let Ok(Some(entry)) = entries.next_entry().await {
        let name = entry.file_name().to_string_lossy().into_owned();
        let is_sidecar = Path::new(&name)
            .extension()
            .is_some_and(|e| SIDECARS.contains(&e.to_string_lossy().to_ascii_lowercase().as_str()));
        if is_sidecar && let Some(rest) = name.strip_prefix(&prefix) {
            let target = new.with_file_name(format!("{new_stem}.{rest}"));
            if !exists(&target).await
                && let Err(e) = move_file(&entry.path(), &target).await
            {
                tracing::warn!(error = %e, file = %name, "could not move subtitle file");
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn moves_without_overwriting_and_takes_subtitles_along() {
        let root = tempfile::tempdir().unwrap();
        let src = root.path().join("dl");
        let dest = root.path().join("Videos");
        std::fs::create_dir_all(&src).unwrap();
        std::fs::create_dir_all(&dest).unwrap();
        std::fs::write(src.join("Movie.mp4"), b"new").unwrap();
        std::fs::write(src.join("Movie.en.vtt"), b"subs").unwrap();
        std::fs::write(src.join("Movie Night.mp4"), b"other").unwrap();
        std::fs::write(dest.join("Movie.mp4"), b"existing").unwrap();

        let moved = move_into(&src.join("Movie.mp4"), &dest).await.unwrap();
        assert_eq!(moved, dest.join("Movie (1).mp4"));
        assert_eq!(std::fs::read(&moved).unwrap(), b"new");
        assert_eq!(std::fs::read(dest.join("Movie.mp4")).unwrap(), b"existing");
        assert_eq!(
            std::fs::read(dest.join("Movie (1).en.vtt")).unwrap(),
            b"subs"
        );
        assert!(src.join("Movie Night.mp4").exists(), "unrelated files stay");
        assert!(!src.join("Movie.mp4").exists());
    }

    #[tokio::test]
    async fn a_file_already_in_place_is_left_alone() {
        let root = tempfile::tempdir().unwrap();
        let f = root.path().join("a.mp3");
        std::fs::write(&f, b"x").unwrap();
        assert_eq!(move_into(&f, root.path()).await.unwrap(), f);
    }
}
