//! Requests from the extension. Parsed in two steps so unknown fields are
//! rejected at every level: an envelope `{id, type, payload?}`, then a
//! per-command payload with `deny_unknown_fields`.

use serde::{Deserialize, Serialize};
use serde_json::Value;

/// A validated request.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Request {
    pub id: String,
    pub command: Command,
}

/// The only operations the extension may ask for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Command {
    Ping,
    AddDownload(AddDownload),
    ListDownloads,
    Pause {
        download_id: String,
    },
    Resume {
        download_id: String,
    },
    Cancel {
        download_id: String,
    },
    /// Start receiving `task`, `progress` and `removed` events.
    Subscribe,
    /// Open a page in the app's Media Capture screen (formats are chosen there).
    CaptureMedia(CaptureMedia),
}

/// A page or stream to inspect in the app. Nothing downloads until the user
/// picks a format in the app.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct CaptureMedia {
    pub url: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub page_url: Option<String>,
}

/// A download request from the browser. Deliberately narrower than the
/// app's own request: no destination folder and no arbitrary headers, so a
/// compromised extension can't choose where files go or inject credentials.
/// It may only name one plain `subfolder` inside the app's default folder.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct AddDownload {
    pub url: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub filename: Option<String>,
    /// Sent as the `Referer` header; many media hosts require it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub referrer: Option<String>,
    /// Page the download was found on (recorded, not sent to the server).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub page_url: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub start_paused: Option<bool>,
    /// Save into this folder inside the default download folder (one plain
    /// name, created if missing). Absent: the default folder.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub subfolder: Option<String>,
}

/// Longest `subfolder` name accepted from the extension.
pub const MAX_SUBFOLDER_CHARS: usize = 100;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Envelope {
    id: String,
    #[serde(rename = "type")]
    kind: String,
    #[serde(default)]
    payload: Option<Value>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct DownloadRef {
    download_id: String,
}

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("invalid request: {0}")]
pub struct InvalidRequest(pub String);

fn invalid(msg: impl Into<String>) -> InvalidRequest {
    InvalidRequest(msg.into())
}

/// Parses and validates one request. `bytes` must already be size-checked.
pub fn parse_request(bytes: &[u8]) -> Result<Request, InvalidRequest> {
    let envelope: Envelope =
        serde_json::from_slice(bytes).map_err(|e| invalid(format!("malformed message: {e}")))?;
    validate_id(&envelope.id)?;
    let payload = envelope.payload.filter(|p| !p.is_null());
    let no_payload = |command: Command| {
        if payload.is_some() {
            Err(invalid(format!("`{}` takes no payload", envelope.kind)))
        } else {
            Ok(command)
        }
    };
    let command = match envelope.kind.as_str() {
        "ping" => no_payload(Command::Ping)?,
        "listDownloads" => no_payload(Command::ListDownloads)?,
        "subscribe" => no_payload(Command::Subscribe)?,
        "addDownload" => {
            let add: AddDownload = take_payload(payload, "addDownload")?;
            validate_add(&add)?;
            Command::AddDownload(add)
        }
        "captureMedia" => {
            let capture: CaptureMedia = take_payload(payload, "captureMedia")?;
            validate_http_url("url", &capture.url)?;
            if let Some(p) = &capture.page_url {
                validate_http_url("pageUrl", p)?;
            }
            Command::CaptureMedia(capture)
        }
        kind @ ("pause" | "resume" | "cancel") => {
            let r: DownloadRef = take_payload(payload, kind)?;
            validate_uuid(&r.download_id)?;
            let download_id = r.download_id;
            match kind {
                "pause" => Command::Pause { download_id },
                "resume" => Command::Resume { download_id },
                _ => Command::Cancel { download_id },
            }
        }
        other => return Err(invalid(format!("unknown request type `{other}`"))),
    };
    Ok(Request {
        id: envelope.id,
        command,
    })
}

fn take_payload<T: for<'de> Deserialize<'de>>(
    payload: Option<Value>,
    kind: &str,
) -> Result<T, InvalidRequest> {
    let value = payload.ok_or_else(|| invalid(format!("`{kind}` needs a payload")))?;
    serde_json::from_value(value).map_err(|e| invalid(format!("bad `{kind}` payload: {e}")))
}

fn validate_id(id: &str) -> Result<(), InvalidRequest> {
    let ok = (1..=64).contains(&id.len())
        && id
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_');
    if ok {
        Ok(())
    } else {
        Err(invalid(
            "id must be 1–64 characters of A–Z, a–z, 0–9, - or _",
        ))
    }
}

fn validate_http_url(field: &str, url: &str) -> Result<(), InvalidRequest> {
    let lower = url.trim_start().to_ascii_lowercase();
    if url.len() > 8192 {
        return Err(invalid(format!("{field} is longer than 8192 characters")));
    }
    if lower.starts_with("https://") || lower.starts_with("http://") {
        Ok(())
    } else {
        Err(invalid(format!("{field} must be an http or https URL")))
    }
}

fn validate_add(add: &AddDownload) -> Result<(), InvalidRequest> {
    validate_http_url("url", &add.url)?;
    if let Some(r) = &add.referrer {
        validate_http_url("referrer", r)?;
    }
    if let Some(p) = &add.page_url {
        validate_http_url("pageUrl", p)?;
    }
    if let Some(name) = &add.filename
        && (name.len() > 255
            || name.contains(['/', '\\'])
            || name == ".."
            || name.chars().any(char::is_control))
    {
        return Err(invalid("filename must be a plain file name"));
    }
    if let Some(folder) = &add.subfolder {
        let name = folder.trim();
        if name.is_empty()
            || name.chars().count() > MAX_SUBFOLDER_CHARS
            || name.contains(['/', '\\'])
            || name.starts_with('.')
            || name.chars().any(char::is_control)
        {
            return Err(invalid(
                "subfolder must be one plain folder name of at most 100 characters",
            ));
        }
    }
    Ok(())
}

fn validate_uuid(id: &str) -> Result<(), InvalidRequest> {
    let bytes = id.as_bytes();
    let ok = bytes.len() == 36
        && bytes.iter().enumerate().all(|(i, b)| match i {
            8 | 13 | 18 | 23 => *b == b'-',
            _ => b.is_ascii_hexdigit(),
        });
    if ok {
        Ok(())
    } else {
        Err(invalid("downloadId must be a UUID"))
    }
}

impl Serialize for Request {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        use serde::ser::SerializeMap;
        let (kind, payload): (&str, Option<Value>) = match &self.command {
            Command::Ping => ("ping", None),
            Command::ListDownloads => ("listDownloads", None),
            Command::Subscribe => ("subscribe", None),
            Command::AddDownload(add) => (
                "addDownload",
                Some(serde_json::to_value(add).map_err(serde::ser::Error::custom)?),
            ),
            Command::CaptureMedia(c) => (
                "captureMedia",
                Some(serde_json::to_value(c).map_err(serde::ser::Error::custom)?),
            ),
            Command::Pause { download_id } => (
                "pause",
                Some(serde_json::json!({ "downloadId": download_id })),
            ),
            Command::Resume { download_id } => (
                "resume",
                Some(serde_json::json!({ "downloadId": download_id })),
            ),
            Command::Cancel { download_id } => (
                "cancel",
                Some(serde_json::json!({ "downloadId": download_id })),
            ),
        };
        let mut map = serializer.serialize_map(None)?;
        map.serialize_entry("id", &self.id)?;
        map.serialize_entry("type", kind)?;
        if let Some(p) = payload {
            map.serialize_entry("payload", &p)?;
        }
        map.end()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fixtures() -> Value {
        let path = concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../packages/shared/fixtures/protocol/requests.json"
        );
        serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap()
    }

    #[test]
    fn every_valid_fixture_parses_and_round_trips() {
        for message in fixtures()["valid"].as_array().unwrap() {
            let bytes = serde_json::to_vec(message).unwrap();
            let request = parse_request(&bytes).unwrap_or_else(|e| panic!("{message}: {e}"));
            // Forwarding re-serialises; the app must parse the same request.
            let again = parse_request(&serde_json::to_vec(&request).unwrap()).unwrap();
            assert_eq!(request, again);
        }
    }

    #[test]
    fn every_invalid_fixture_is_rejected() {
        for case in fixtures()["invalid"].as_array().unwrap() {
            let bytes = serde_json::to_vec(&case["message"]).unwrap();
            assert!(
                parse_request(&bytes).is_err(),
                "accepted invalid fixture: {}",
                case["name"]
            );
        }
    }

    #[test]
    fn parses_add_download_fields() {
        let r = parse_request(br#"{"id":"x","type":"addDownload","payload":{"url":"https://e.com/a","referrer":"https://e.com/","startPaused":true}}"#).unwrap();
        let Command::AddDownload(add) = r.command else {
            panic!("wrong command")
        };
        assert_eq!(add.referrer.as_deref(), Some("https://e.com/"));
        assert_eq!(add.start_paused, Some(true));
    }

    #[test]
    fn subfolder_must_be_one_plain_name() {
        let parse = |folder: &str| {
            let msg = serde_json::json!({ "id": "x", "type": "addDownload",
                "payload": { "url": "https://e.com/a.mp4", "subfolder": folder } });
            parse_request(&serde_json::to_vec(&msg).unwrap())
        };
        assert!(parse("Tabs 2026-12-29").is_ok());
        for bad in [
            "",
            "  ",
            "../up",
            "a/b",
            "a\\b",
            "..",
            ".hidden",
            "x\u{7}",
            &"x".repeat(101),
        ] {
            assert!(parse(bad).is_err(), "accepted {bad:?}");
        }
    }

    #[test]
    fn rejects_garbage_bytes() {
        assert!(parse_request(b"\xff\xfe").is_err());
        assert!(parse_request(b"").is_err());
    }
}
