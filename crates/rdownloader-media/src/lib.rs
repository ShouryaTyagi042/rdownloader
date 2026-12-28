//! ffprobe metadata and ffmpeg thumbnails for the library.
//!
//! Every call runs the tool with a fixed argument list, the file path after
//! `-i` (never interpreted as an option), a timeout, and output caps. The
//! child is killed if the caller goes away.

mod probe;

use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::time::Duration;

use async_trait::async_trait;
use rdownloader_core::library::{MediaProber, ProbeError, ProbeInfo};
use rdownloader_core::tools::locate;
use tokio::io::AsyncReadExt;
use tokio::process::Command;

pub use probe::parse_ffprobe;

/// Environment overrides for the tool paths.
pub const ENV_FFPROBE: &str = "RDOWNLOADER_FFPROBE";
pub const ENV_FFMPEG: &str = "RDOWNLOADER_FFMPEG";

const PROBE_TIMEOUT: Duration = Duration::from_secs(30);
const THUMB_TIMEOUT: Duration = Duration::from_secs(45);
const MAX_OUTPUT: u64 = 4 * 1024 * 1024;

#[derive(Debug, Clone)]
pub struct FfmpegProber {
    ffprobe: Option<PathBuf>,
    ffmpeg: Option<PathBuf>,
}

impl FfmpegProber {
    /// Finds ffprobe and ffmpeg (env override → `PATH` → Homebrew).
    #[must_use]
    pub fn discover() -> Self {
        Self {
            ffprobe: locate("ffprobe", None, ENV_FFPROBE),
            ffmpeg: locate("ffmpeg", None, ENV_FFMPEG),
        }
    }

    #[must_use]
    pub fn with_paths(ffprobe: Option<PathBuf>, ffmpeg: Option<PathBuf>) -> Self {
        Self { ffprobe, ffmpeg }
    }
}

struct Output {
    success: bool,
    stdout: Vec<u8>,
    stderr: String,
}

async fn run(
    program: &Path,
    args: &[&std::ffi::OsStr],
    timeout: Duration,
) -> Result<Output, ProbeError> {
    let mut child = Command::new(program)
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true)
        .spawn()
        .map_err(|e| ProbeError::Failed(format!("couldn't start {}: {e}", program.display())))?;
    let mut stdout = child
        .stdout
        .take()
        .ok_or_else(|| ProbeError::Failed("no stdout".into()))?;
    let mut stderr = child
        .stderr
        .take()
        .ok_or_else(|| ProbeError::Failed("no stderr".into()))?;
    let work = async {
        let mut out = Vec::new();
        let mut err = Vec::new();
        let mut so = (&mut stdout).take(MAX_OUTPUT);
        let mut se = (&mut stderr).take(64 * 1024);
        let (a, b, status) = tokio::join!(
            so.read_to_end(&mut out),
            se.read_to_end(&mut err),
            child.wait()
        );
        a.and(b).and(status.map(|s| (s, out, err)))
    };
    match tokio::time::timeout(timeout, work).await {
        Ok(Ok((status, stdout, stderr))) => Ok(Output {
            success: status.success(),
            stdout,
            stderr: String::from_utf8_lossy(&stderr).trim().to_owned(),
        }),
        Ok(Err(e)) => Err(ProbeError::Failed(e.to_string())),
        Err(_) => Err(ProbeError::Failed(format!(
            "{} timed out",
            program
                .file_name()
                .map_or_else(String::new, |n| n.to_string_lossy().into_owned())
        ))),
    }
}

fn last_line(s: &str) -> String {
    s.lines()
        .last()
        .unwrap_or("unknown error")
        .chars()
        .take(300)
        .collect()
}

#[async_trait]
impl MediaProber for FfmpegProber {
    fn available(&self) -> bool {
        self.ffprobe.is_some()
    }

    async fn probe(&self, path: &Path) -> Result<ProbeInfo, ProbeError> {
        let ffprobe = self.ffprobe.as_deref().ok_or(ProbeError::ToolMissing)?;
        let args: [&std::ffi::OsStr; 9] = [
            "-v".as_ref(),
            "error".as_ref(),
            "-print_format".as_ref(),
            "json".as_ref(),
            "-show_format".as_ref(),
            "-show_streams".as_ref(),
            "-i".as_ref(),
            path.as_os_str(),
            "-hide_banner".as_ref(),
        ];
        let out = run(ffprobe, &args, PROBE_TIMEOUT).await?;
        if !out.success {
            return Err(ProbeError::Failed(last_line(&out.stderr)));
        }
        parse_ffprobe(&out.stdout)
    }

    async fn thumbnail(&self, path: &Path, at: f64, out: &Path) -> Result<(), ProbeError> {
        let ffmpeg = self.ffmpeg.as_deref().ok_or(ProbeError::ToolMissing)?;
        let tmp = out.with_extension("tmp.jpg");
        let at = (at.is_finite() && at > 0.0).then(|| format!("{at:.3}"));
        let mut all: Vec<&std::ffi::OsStr> = vec![
            "-hide_banner".as_ref(),
            "-loglevel".as_ref(),
            "error".as_ref(),
        ];
        // Seeking (even to 0) loses the single cover-art packet of audio files.
        if let Some(at) = &at {
            all.push("-ss".as_ref());
            all.push(at.as_ref());
        }
        all.extend::<[&std::ffi::OsStr; 12]>([
            "-i".as_ref(),
            path.as_os_str(),
            "-map".as_ref(),
            "0:v:0".as_ref(),
            "-frames:v".as_ref(),
            "1".as_ref(),
            "-vf".as_ref(),
            // JPEG needs full-range YUV; PNG covers and odd sources aren't.
            "scale=320:-2:force_original_aspect_ratio=decrease,format=yuvj420p".as_ref(),
            "-q:v".as_ref(),
            "4".as_ref(),
            "-y".as_ref(),
            tmp.as_os_str(),
        ]);
        let result = run(ffmpeg, &all, THUMB_TIMEOUT).await;
        let ok = matches!(&result, Ok(o) if o.success)
            && tokio::fs::metadata(&tmp).await.is_ok_and(|m| m.len() > 0);
        if !ok {
            let _ = tokio::fs::remove_file(&tmp).await;
            return Err(match result {
                Ok(o) => ProbeError::Failed(last_line(&o.stderr)),
                Err(e) => e,
            });
        }
        tokio::fs::rename(&tmp, out)
            .await
            .map_err(|e| ProbeError::Failed(format!("couldn't save the thumbnail: {e}")))
    }
}
