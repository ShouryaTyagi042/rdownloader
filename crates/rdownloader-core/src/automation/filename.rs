//! Smart file names for direct downloads: a readable name from the link
//! (percent-decoded, query stripped, sanitised), left to the server's
//! `Content-Disposition` when the link has no useful name, and never
//! overwriting an existing file.

use std::path::Path;

use crate::playlist::sanitize_component;

/// Link names that say nothing about the file; the server's suggested name
/// is better.
const GENERIC: &[&str] = &[
    "download",
    "file",
    "get",
    "index",
    "view",
    "attachment",
    "fetch",
    "dl",
    "open",
];

/// A readable file name from a URL path, or `None` when the link doesn't
/// carry one (then the engine uses the server's suggested name).
#[must_use]
pub fn from_url(url: &url::Url) -> Option<String> {
    let last = url.path_segments()?.rev().find(|s| !s.is_empty())?;
    let decoded = percent_decode(last);
    let name = sanitize_component(&decoded);
    let path = Path::new(&name);
    let stem = path.file_stem()?.to_string_lossy().to_ascii_lowercase();
    let ext = path
        .extension()
        .map(|e| e.to_string_lossy().to_ascii_lowercase());
    let script = ext
        .as_deref()
        .is_some_and(|e| matches!(e, "php" | "asp" | "aspx" | "jsp" | "cgi" | "html" | "htm"));
    if name.is_empty() || ext.is_none() || script || GENERIC.contains(&stem.as_str()) {
        return None;
    }
    Some(name)
}

fn percent_decode(s: &str) -> String {
    let bytes = s.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%'
            && i + 2 < bytes.len()
            && let Ok(b) = u8::from_str_radix(&s[i + 1..i + 3], 16)
        {
            out.push(b);
            i += 3;
            continue;
        }
        out.push(if bytes[i] == b'+' { b' ' } else { bytes[i] });
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// `name`, or `name (1).ext`, `name (2).ext`… — the first that doesn't exist
/// in `dir`.
#[must_use]
pub fn unique_in(dir: &Path, name: &str) -> String {
    if !dir.join(name).exists() {
        return name.to_owned();
    }
    let path = Path::new(name);
    let stem = path
        .file_stem()
        .map_or_default(|s| s.to_string_lossy().into_owned());
    let ext = path
        .extension()
        .map_or_default(|e| format!(".{}", e.to_string_lossy()));
    (1..10_000)
        .map(|n| format!("{stem} ({n}){ext}"))
        .find(|candidate| !dir.join(candidate).exists())
        .unwrap_or_else(|| format!("{stem} ({}){ext}", uuid::Uuid::new_v4()))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn name(u: &str) -> Option<String> {
        from_url(&url::Url::parse(u).unwrap())
    }

    #[test]
    fn readable_names_from_links() {
        assert_eq!(
            name("https://x.org/files/Annual%20Report%202026.pdf?token=abc"),
            Some("Annual Report 2026.pdf".into())
        );
        assert_eq!(
            name("https://x.org/a/b/archive.tar.gz/"),
            Some("archive.tar.gz".into())
        );
        assert_eq!(
            name("https://x.org/dl/what%3Fis%3Athis.zip"),
            Some("what_is_this.zip".into())
        );
        assert_eq!(name("https://x.org/download"), None);
        assert_eq!(name("https://x.org/download.zip"), None, "generic stem");
        assert_eq!(name("https://x.org/get.php?id=4"), None);
        assert_eq!(name("https://x.org/"), None);
        assert_eq!(
            name("https://x.org/%2e%2e%2fetc%2fpasswd.txt"),
            Some("_etc_passwd.txt".into())
        );
    }

    #[test]
    fn never_overwrites() {
        let dir = tempfile::tempdir().unwrap();
        assert_eq!(unique_in(dir.path(), "a.pdf"), "a.pdf");
        std::fs::write(dir.path().join("a.pdf"), b"x").unwrap();
        std::fs::write(dir.path().join("a (1).pdf"), b"x").unwrap();
        assert_eq!(unique_in(dir.path(), "a.pdf"), "a (2).pdf");
    }
}
