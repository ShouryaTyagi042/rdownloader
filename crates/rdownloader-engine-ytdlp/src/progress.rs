//! yt-dlp machine-readable output lines (set up by `args::download_args`):
//!
//! - `RDL {json}`: download progress (`downloaded_bytes`, `total_bytes`, `speed`…)
//! - `RDLPP {json}`: post-processor started/finished (`postprocessor`)
//! - `RDLPATH <path>`: final file path after moving it into place

use std::path::PathBuf;

use serde::Deserialize;

pub const PROGRESS_PREFIX: &str = "RDL ";
pub const POSTPROCESS_PREFIX: &str = "RDLPP ";
pub const PATH_PREFIX: &str = "RDLPATH ";

#[derive(Debug, Clone, PartialEq)]
pub enum Line {
    Progress {
        downloaded: u64,
        total: Option<u64>,
        speed: Option<f64>,
    },
    /// A post-processor began (merging, audio conversion…). File moves are
    /// reported as `None` because they aren't user-visible processing.
    PostProcess(Option<String>),
    FinalPath(PathBuf),
    Other,
}

#[derive(Deserialize)]
struct ProgressJson {
    #[serde(default)]
    status: Option<String>,
    #[serde(default)]
    downloaded_bytes: Option<f64>,
    #[serde(default)]
    total_bytes: Option<f64>,
    #[serde(default)]
    total_bytes_estimate: Option<f64>,
    #[serde(default)]
    speed: Option<f64>,
}

#[derive(Deserialize)]
struct PostProcessJson {
    status: String,
    postprocessor: String,
}

#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
fn bytes(v: Option<f64>) -> Option<u64> {
    v.filter(|n| n.is_finite() && *n >= 0.0).map(|n| n as u64)
}

#[must_use]
pub fn parse(line: &str) -> Line {
    if let Some(json) = line.strip_prefix(PROGRESS_PREFIX) {
        if let Ok(p) = serde_json::from_str::<ProgressJson>(json)
            && p.status.as_deref() != Some("error")
        {
            return Line::Progress {
                downloaded: bytes(p.downloaded_bytes).unwrap_or(0),
                total: bytes(p.total_bytes).or_else(|| bytes(p.total_bytes_estimate)),
                speed: p.speed.filter(|s| s.is_finite() && *s >= 0.0),
            };
        }
        return Line::Other;
    }
    if let Some(json) = line.strip_prefix(POSTPROCESS_PREFIX) {
        if let Ok(p) = serde_json::from_str::<PostProcessJson>(json)
            && p.status == "started"
        {
            let visible = !matches!(
                p.postprocessor.as_str(),
                "MoveFiles" | "MoveFilesAfterDownload"
            );
            return Line::PostProcess(visible.then_some(p.postprocessor));
        }
        return Line::Other;
    }
    if let Some(path) = line.strip_prefix(PATH_PREFIX) {
        let path = path.trim_end();
        if !path.is_empty() {
            return Line::FinalPath(PathBuf::from(path));
        }
    }
    Line::Other
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_progress_with_estimates() {
        assert_eq!(
            parse(
                r#"RDL {"status": "downloading", "downloaded_bytes": 1024, "total_bytes": 32058, "speed": 512.5}"#
            ),
            Line::Progress {
                downloaded: 1024,
                total: Some(32058),
                speed: Some(512.5)
            }
        );
        assert_eq!(
            parse(
                r#"RDL {"status": "downloading", "downloaded_bytes": 10, "total_bytes_estimate": 99.7, "speed": null}"#
            ),
            Line::Progress {
                downloaded: 10,
                total: Some(99),
                speed: None
            }
        );
    }

    #[test]
    fn parses_post_processing_and_hides_file_moves() {
        assert_eq!(
            parse(r#"RDLPP {"status": "started", "postprocessor": "Merger"}"#),
            Line::PostProcess(Some("Merger".into()))
        );
        assert_eq!(
            parse(r#"RDLPP {"status": "started", "postprocessor": "MoveFiles"}"#),
            Line::PostProcess(None)
        );
        assert_eq!(
            parse(r#"RDLPP {"status": "finished", "postprocessor": "Merger"}"#),
            Line::Other
        );
    }

    #[test]
    fn parses_final_path() {
        assert_eq!(
            parse("RDLPATH /tmp/a b/clip [x].mp4\n"),
            Line::FinalPath("/tmp/a b/clip [x].mp4".into())
        );
        assert_eq!(parse("RDLPATH "), Line::Other);
    }

    #[test]
    fn ignores_everything_else() {
        for l in ["[download] 10%", "RDL not json", "", "RDLPP {}", "ERROR: x"] {
            assert_eq!(parse(l), Line::Other, "{l:?}");
        }
    }
}
