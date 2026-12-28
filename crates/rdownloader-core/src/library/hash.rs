//! Duplicate detection hashes. A cheap partial hash (size + first and last
//! MiB) finds candidates; the full-file BLAKE3 runs only when a candidate
//! exists. Both run on Tokio's blocking pool, never on async workers or the
//! UI thread.

use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};

const EDGE: u64 = 1024 * 1024;

/// Hashes of a file: `partial` always; `full` too when the file is small
/// enough that the partial hash already covers every byte.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Hashes {
    pub size: u64,
    pub partial: String,
    pub full: Option<String>,
}

pub async fn partial(path: &Path) -> std::io::Result<Hashes> {
    let path = path.to_path_buf();
    blocking(move || partial_sync(&path)).await
}

pub async fn full(path: &Path) -> std::io::Result<String> {
    let path = path.to_path_buf();
    blocking(move || full_sync(&path)).await
}

async fn blocking<T: Send + 'static>(
    f: impl FnOnce() -> std::io::Result<T> + Send + 'static,
) -> std::io::Result<T> {
    tokio::task::spawn_blocking(f)
        .await
        .map_err(|e| std::io::Error::other(format!("hashing task failed: {e}")))?
}

fn partial_sync(path: &PathBuf) -> std::io::Result<Hashes> {
    let mut file = File::open(path)?;
    let size = file.metadata()?.len();
    let mut hasher = blake3::Hasher::new();
    hasher.update(&size.to_le_bytes());
    if size <= 2 * EDGE {
        let mut whole = blake3::Hasher::new();
        let mut buf = Vec::with_capacity(usize::try_from(size).unwrap_or(0));
        file.read_to_end(&mut buf)?;
        hasher.update(&buf);
        whole.update(&buf);
        return Ok(Hashes {
            size,
            partial: hasher.finalize().to_hex().to_string(),
            full: Some(whole.finalize().to_hex().to_string()),
        });
    }
    let edge = usize::try_from(EDGE).unwrap_or(usize::MAX);
    let mut buf = vec![0; edge];
    file.read_exact(&mut buf)?;
    hasher.update(&buf);
    file.seek(SeekFrom::End(-i64::try_from(EDGE).unwrap_or(i64::MAX)))?;
    file.read_exact(&mut buf)?;
    hasher.update(&buf);
    Ok(Hashes {
        size,
        partial: hasher.finalize().to_hex().to_string(),
        full: None,
    })
}

fn full_sync(path: &PathBuf) -> std::io::Result<String> {
    let mut hasher = blake3::Hasher::new();
    hasher.update_reader(File::open(path)?)?;
    Ok(hasher.finalize().to_hex().to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn small_files_get_both_hashes_at_once() {
        let dir = tempfile::tempdir().unwrap();
        let a = dir.path().join("a");
        std::fs::write(&a, b"hello").unwrap();
        let h = partial(&a).await.unwrap();
        assert_eq!(h.size, 5);
        assert_eq!(h.full.as_deref(), Some(full(&a).await.unwrap().as_str()));
    }

    #[tokio::test]
    async fn partial_hash_ignores_the_middle_but_full_does_not() {
        let dir = tempfile::tempdir().unwrap();
        let size = 3 * 1024 * 1024;
        let a = dir.path().join("a");
        let b = dir.path().join("b");
        let mut bytes = vec![7u8; size];
        std::fs::write(&a, &bytes).unwrap();
        bytes[size / 2] = 8; // differs only in the middle
        std::fs::write(&b, &bytes).unwrap();
        let (ha, hb) = (partial(&a).await.unwrap(), partial(&b).await.unwrap());
        assert_eq!(ha.full, None);
        assert_eq!(ha.partial, hb.partial, "same size and edges");
        assert_ne!(full(&a).await.unwrap(), full(&b).await.unwrap());
    }
}
