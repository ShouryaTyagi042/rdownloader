//! aria2 configuration and secrets.
//!
//! The RPC secret is passed in a config file created with mode 0600, never on
//! the command line, where any local user could read it with `ps`.

use std::fmt::Write as _;
use std::path::Path;

use rdownloader_core::engine_settings::EngineSettings;

/// Inputs for one aria2 launch.
#[derive(Debug, Clone)]
pub struct ConfInputs<'a> {
    pub port: u16,
    pub secret: &'a str,
    pub download_dir: &'a Path,
    pub settings: &'a EngineSettings,
    /// aria2 exits on its own when this process dies (even on SIGKILL).
    pub parent_pid: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("download folder path contains a line break and can't be written to aria2's config")]
pub struct ConfError;

/// Renders aria2's config file.
pub fn render(inputs: &ConfInputs<'_>) -> Result<String, ConfError> {
    let dir = inputs.download_dir.to_string_lossy();
    if dir.contains(['\n', '\r']) {
        return Err(ConfError);
    }
    let s = inputs.settings;
    let mut out = String::new();
    let mut line = |k: &str, v: &dyn std::fmt::Display| {
        let _ = writeln!(out, "{k}={v}");
    };
    // RPC: WebSocket + HTTP JSON-RPC on loopback only, authenticated.
    line("enable-rpc", &"true");
    line("rpc-listen-all", &"false");
    line("rpc-listen-port", &inputs.port);
    line("rpc-secret", &inputs.secret);
    line("rpc-allow-origin-all", &"false");
    line("rpc-max-request-size", &"2M");
    // Lifecycle: never outlive the app.
    line("stop-with-process", &inputs.parent_pid);
    line("daemon", &"false");
    // Downloads.
    line("dir", &dir);
    line("continue", &"true");
    line("auto-file-renaming", &"true");
    line("allow-overwrite", &"false");
    line("file-allocation", &"none");
    line("check-integrity", &"true");
    line("max-concurrent-downloads", &s.max_concurrent_downloads);
    line("split", &s.connections_per_download);
    line(
        "max-connection-per-server",
        &s.max_connections_per_server.min(16),
    );
    line("min-split-size", &format!("{}M", s.min_split_size_mib));
    line(
        "max-overall-download-limit",
        &s.max_overall_download_limit_bps,
    );
    line("max-tries", &s.max_tries);
    line("retry-wait", &s.retry_wait_secs);
    line("connect-timeout", &"30");
    line("timeout", &"60");
    // Keep finished entries queryable so the app can read final status.
    line("max-download-result", &"1000");
    // Quiet console; the app logs what matters.
    line("console-log-level", &"warn");
    line("summary-interval", &"0");
    line("show-console-readout", &"false");
    line("enable-color", &"false");
    Ok(out)
}

/// 256-bit random secret as hex.
#[must_use]
pub fn random_secret() -> String {
    random_hex::<32>()
}

/// A random aria2 GID (16 hex characters).
#[must_use]
pub fn random_gid() -> String {
    loop {
        let gid = random_hex::<8>();
        // aria2 rejects the all-zero GID.
        if gid.bytes().any(|b| b != b'0') {
            return gid;
        }
    }
}

fn random_hex<const N: usize>() -> String {
    let mut bytes = [0u8; N];
    getrandom::fill(&mut bytes).expect("the OS random number generator is unavailable");
    bytes.iter().fold(String::with_capacity(N * 2), |mut s, b| {
        let _ = write!(s, "{b:02x}");
        s
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn conf() -> String {
        render(&ConfInputs {
            port: 6800,
            secret: "s3cret",
            download_dir: Path::new("/Users/me/My Downloads"),
            settings: &EngineSettings::default(),
            parent_pid: 42,
        })
        .unwrap()
    }

    #[test]
    fn rpc_is_loopback_only_and_authenticated() {
        let c = conf();
        assert!(c.contains("rpc-listen-all=false\n"));
        assert!(c.contains("rpc-secret=s3cret\n"));
        assert!(c.contains("rpc-allow-origin-all=false\n"));
        assert!(c.contains("rpc-listen-port=6800\n"));
    }

    #[test]
    fn ties_aria2_lifetime_to_the_app() {
        assert!(conf().contains("stop-with-process=42\n"));
    }

    #[test]
    fn maps_engine_settings() {
        let c = conf();
        let d = EngineSettings::default();
        assert!(c.contains(&format!(
            "max-concurrent-downloads={}\n",
            d.max_concurrent_downloads
        )));
        assert!(c.contains(&format!("split={}\n", d.connections_per_download)));
        assert!(c.contains(&format!("min-split-size={}M\n", d.min_split_size_mib)));
        assert!(c.contains("continue=true\n"));
        assert!(c.contains("dir=/Users/me/My Downloads\n"));
    }

    #[test]
    fn refuses_line_breaks_in_paths() {
        let err = render(&ConfInputs {
            port: 1,
            secret: "s",
            download_dir: Path::new("/tmp/evil\nrpc-listen-all=true"),
            settings: &EngineSettings::default(),
            parent_pid: 1,
        });
        assert_eq!(err, Err(ConfError));
    }

    #[test]
    fn secrets_and_gids_have_the_right_shape() {
        let secret = random_secret();
        assert_eq!(secret.len(), 64);
        assert_ne!(secret, random_secret());
        let gid = random_gid();
        assert_eq!(gid.len(), 16);
        assert!(gid.chars().all(|c| c.is_ascii_hexdigit()));
    }
}
