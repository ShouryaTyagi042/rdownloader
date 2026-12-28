//! Validation of download requests coming from the UI or the extension.
//! Nothing reaches the database or an engine without passing through here.

use std::path::{Path, PathBuf};

use url::Url;

use crate::download::{AddDownloadRequest, Checksum, DownloadOrigin, HttpHeader};
use crate::media::{MediaInfo, MediaSelection};

const MAX_URL_LEN: usize = 8192;
const MAX_FILENAME_BYTES: usize = 255;
const MAX_HEADERS: usize = 32;
const MAX_HEADER_VALUE_LEN: usize = 8192;

/// Headers that carry credentials. They're sent to the engine but never
/// written to the database or logs.
const SENSITIVE_HEADERS: &[&str] = &["authorization", "proxy-authorization", "cookie"];

/// Headers the engine manages itself and a request must not override.
const RESERVED_HEADERS: &[&str] = &["host", "range", "content-length", "connection"];

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum ValidationError {
    #[error("URL is not valid: {0}")]
    Url(String),
    #[error("only http and https URLs are supported")]
    UnsupportedScheme,
    #[error("file name is not allowed: {0}")]
    Filename(String),
    #[error("destination must be an existing absolute folder: {0}")]
    Destination(String),
    #[error("header is not allowed: {0}")]
    Header(String),
    #[error("checksum is not valid: {0}")]
    Checksum(String),
    #[error("{0}")]
    Media(String),
    #[error("naming template {0}")]
    Template(String),
    /// An invalid setting or rule (message names the field).
    #[error("{0}")]
    Setting(String),
    #[error("a {0} download can't be removed; pause or cancel it first")]
    NotRemovable(&'static str),
    #[error("{field} must be between {min} and {max}")]
    OutOfRange {
        field: &'static str,
        min: u32,
        max: u32,
    },
}

/// A request that passed validation. Headers are split by sensitivity so the
/// caller can't persist credentials by accident.
#[derive(Debug, Clone, PartialEq)]
pub struct ValidatedRequest {
    pub url: Url,
    pub filename: Option<String>,
    pub destination_dir: PathBuf,
    pub safe_headers: Vec<HttpHeader>,
    pub sensitive_headers: Vec<HttpHeader>,
    pub checksum: Option<Checksum>,
    pub start_paused: bool,
    pub connections: Option<u32>,
    pub speed_limit_bps: Option<u64>,
    pub origin: DownloadOrigin,
    pub page_url: Option<String>,
    pub media: Option<MediaSelection>,
    pub media_info: Option<MediaInfo>,
}

pub fn validate_request(
    request: &AddDownloadRequest,
    default_dir: &Path,
) -> Result<ValidatedRequest, ValidationError> {
    let url = validate_url(&request.url)?;
    let filename = request
        .filename
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(validate_filename)
        .transpose()?;
    let destination_dir = validate_destination(request.destination_dir.as_deref(), default_dir)?;
    let (safe_headers, sensitive_headers) =
        validate_headers(request.headers.as_deref().unwrap_or_default())?;
    let checksum = request
        .checksum
        .as_ref()
        .map(validate_checksum)
        .transpose()?;

    if let Some(n) = request.connections
        && !(1..=16).contains(&n)
    {
        return Err(ValidationError::OutOfRange {
            field: "connections",
            min: 1,
            max: 16,
        });
    }

    Ok(ValidatedRequest {
        url,
        filename,
        destination_dir,
        safe_headers,
        sensitive_headers,
        checksum,
        start_paused: request.start_paused.unwrap_or(false),
        connections: request.connections,
        speed_limit_bps: request.speed_limit_bps.filter(|&bps| bps > 0),
        origin: request.origin.unwrap_or_default(),
        media: match &request.media {
            Some(m) => {
                m.validate()?;
                Some(m.clone())
            }
            None => None,
        },
        media_info: request.media_info.clone().map(MediaInfo::sanitized),
        page_url: request
            .page_url
            .as_deref()
            .map(validate_url)
            .transpose()?
            .map(|u| u.to_string()),
    })
}

pub fn validate_url(raw: &str) -> Result<Url, ValidationError> {
    let raw = raw.trim();
    if raw.len() > MAX_URL_LEN {
        return Err(ValidationError::Url("longer than 8192 characters".into()));
    }
    let url = Url::parse(raw).map_err(|e| ValidationError::Url(e.to_string()))?;
    if !matches!(url.scheme(), "http" | "https") {
        return Err(ValidationError::UnsupportedScheme);
    }
    if url.host_str().is_none_or(str::is_empty) {
        return Err(ValidationError::Url("missing host".into()));
    }
    Ok(url)
}

/// A bare file name: no directories, no traversal, no control characters.
pub fn validate_filename(name: &str) -> Result<String, ValidationError> {
    let reject = |why: &str| Err(ValidationError::Filename(format!("{name:?} ({why})")));
    if name.len() > MAX_FILENAME_BYTES {
        return reject("longer than 255 bytes");
    }
    if name == "." || name == ".." {
        return reject("reserved name");
    }
    if name.contains(['/', '\\']) {
        return reject("contains a path separator");
    }
    if name.chars().any(char::is_control) {
        return reject("contains control characters");
    }
    if cfg!(windows) && name.contains([':', '*', '?', '"', '<', '>', '|']) {
        return reject("contains a character Windows forbids");
    }
    Ok(name.to_owned())
}

fn validate_destination(dir: Option<&str>, default_dir: &Path) -> Result<PathBuf, ValidationError> {
    let path = match dir.map(str::trim).filter(|s| !s.is_empty()) {
        Some(d) => PathBuf::from(d),
        None => default_dir.to_path_buf(),
    };
    if !path.is_absolute() || !path.is_dir() {
        return Err(ValidationError::Destination(path.display().to_string()));
    }
    Ok(path)
}

fn validate_headers(
    headers: &[HttpHeader],
) -> Result<(Vec<HttpHeader>, Vec<HttpHeader>), ValidationError> {
    if headers.len() > MAX_HEADERS {
        return Err(ValidationError::Header(format!(
            "more than {MAX_HEADERS} headers"
        )));
    }
    let mut safe = Vec::new();
    let mut sensitive = Vec::new();
    for header in headers {
        let name = header.name.trim();
        let value = header.value.trim();
        let is_token = |c: char| c.is_ascii_alphanumeric() || "!#$%&'*+-.^_`|~".contains(c);
        if name.is_empty() || !name.chars().all(is_token) {
            return Err(ValidationError::Header(format!("invalid name {name:?}")));
        }
        if value.len() > MAX_HEADER_VALUE_LEN || value.contains(['\r', '\n', '\0']) {
            return Err(ValidationError::Header(format!("invalid value for {name}")));
        }
        let lower = name.to_ascii_lowercase();
        if RESERVED_HEADERS.contains(&lower.as_str()) {
            return Err(ValidationError::Header(format!(
                "{name} is set by the engine"
            )));
        }
        let clean = HttpHeader {
            name: name.to_owned(),
            value: value.to_owned(),
        };
        if is_sensitive_header(&lower) {
            sensitive.push(clean);
        } else {
            safe.push(clean);
        }
    }
    Ok((safe, sensitive))
}

fn is_sensitive_header(lower_name: &str) -> bool {
    SENSITIVE_HEADERS.contains(&lower_name)
        || ["token", "secret", "auth", "api-key", "apikey", "session"]
            .iter()
            .any(|needle| lower_name.contains(needle))
}

fn validate_checksum(checksum: &Checksum) -> Result<Checksum, ValidationError> {
    let digest = checksum.digest.trim().to_ascii_lowercase();
    if digest.len() != checksum.algorithm.hex_len()
        || !digest.chars().all(|c| c.is_ascii_hexdigit())
    {
        return Err(ValidationError::Checksum(format!(
            "{} digest must be {} hex characters",
            checksum.algorithm.as_str(),
            checksum.algorithm.hex_len()
        )));
    }
    Ok(Checksum {
        algorithm: checksum.algorithm,
        digest,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::download::ChecksumAlgorithm;

    fn request(url: &str) -> AddDownloadRequest {
        AddDownloadRequest {
            url: url.into(),
            ..AddDownloadRequest::default()
        }
    }

    fn tmp() -> tempfile::TempDir {
        tempfile::tempdir().unwrap()
    }

    #[test]
    fn accepts_a_plain_https_url_and_uses_default_dir() {
        let dir = tmp();
        let v = validate_request(&request(" https://example.com/file.zip "), dir.path()).unwrap();
        assert_eq!(v.url.as_str(), "https://example.com/file.zip");
        assert_eq!(v.destination_dir, dir.path());
        assert!(!v.start_paused);
    }

    #[test]
    fn rejects_non_http_schemes() {
        let dir = tmp();
        for url in [
            "file:///etc/passwd",
            "ftp://x/y",
            "javascript:alert(1)",
            "data:text/plain,hi",
        ] {
            assert!(
                validate_request(&request(url), dir.path()).is_err(),
                "{url} accepted"
            );
        }
    }

    #[test]
    fn rejects_garbage_and_option_like_urls() {
        let dir = tmp();
        for url in ["", "not a url", "--dir=/tmp", "http://"] {
            assert!(
                validate_request(&request(url), dir.path()).is_err(),
                "{url:?} accepted"
            );
        }
    }

    #[test]
    fn rejects_path_traversal_in_filename() {
        for name in [
            "../evil",
            "a/b",
            "a\\b",
            "..",
            ".",
            "bad\u{0}name",
            "new\nline",
        ] {
            assert!(validate_filename(name).is_err(), "{name:?} accepted");
        }
        assert_eq!(
            validate_filename("report (1).pdf").unwrap(),
            "report (1).pdf"
        );
    }

    #[test]
    fn blank_filename_means_engine_chooses() {
        let dir = tmp();
        let mut req = request("https://example.com/a");
        req.filename = Some("   ".into());
        assert_eq!(validate_request(&req, dir.path()).unwrap().filename, None);
    }

    #[test]
    fn rejects_missing_or_relative_destination() {
        let dir = tmp();
        let mut req = request("https://example.com/a");
        req.destination_dir = Some("relative".into());
        assert!(matches!(
            validate_request(&req, dir.path()),
            Err(ValidationError::Destination(_))
        ));
        req.destination_dir = Some(dir.path().join("missing").display().to_string());
        assert!(validate_request(&req, dir.path()).is_err());
    }

    #[test]
    fn splits_sensitive_headers_from_safe_ones() {
        let dir = tmp();
        let mut req = request("https://example.com/a");
        req.headers = Some(vec![
            HttpHeader {
                name: "Referer".into(),
                value: "https://example.com/".into(),
            },
            HttpHeader {
                name: "Cookie".into(),
                value: "sid=1".into(),
            },
            HttpHeader {
                name: "X-Auth-Token".into(),
                value: "t".into(),
            },
        ]);
        let v = validate_request(&req, dir.path()).unwrap();
        assert_eq!(v.safe_headers.len(), 1);
        assert_eq!(v.safe_headers[0].name, "Referer");
        assert_eq!(v.sensitive_headers.len(), 2);
    }

    #[test]
    fn rejects_header_injection_and_reserved_headers() {
        let dir = tmp();
        let cases = [
            ("X-A", "1\r\nInjected: yes"),
            ("Bad Name", "v"),
            ("Range", "bytes=0-"),
            ("", "v"),
        ];
        for (name, value) in cases {
            let mut req = request("https://example.com/a");
            req.headers = Some(vec![HttpHeader {
                name: name.into(),
                value: value.into(),
            }]);
            assert!(
                validate_request(&req, dir.path()).is_err(),
                "{name:?}: {value:?} accepted"
            );
        }
    }

    #[test]
    fn normalises_and_checks_checksums() {
        let dir = tmp();
        let mut req = request("https://example.com/a");
        req.checksum = Some(Checksum {
            algorithm: ChecksumAlgorithm::Sha1,
            digest: "A".repeat(40),
        });
        let v = validate_request(&req, dir.path()).unwrap();
        assert_eq!(v.checksum.unwrap().digest, "a".repeat(40));

        req.checksum = Some(Checksum {
            algorithm: ChecksumAlgorithm::Sha256,
            digest: "zz".into(),
        });
        assert!(matches!(
            validate_request(&req, dir.path()),
            Err(ValidationError::Checksum(_))
        ));
    }

    #[test]
    fn rejects_out_of_range_connections() {
        let dir = tmp();
        let mut req = request("https://example.com/a");
        req.connections = Some(0);
        assert!(validate_request(&req, dir.path()).is_err());
        req.connections = Some(17);
        assert!(validate_request(&req, dir.path()).is_err());
        req.connections = Some(16);
        assert!(validate_request(&req, dir.path()).is_ok());
    }
}
