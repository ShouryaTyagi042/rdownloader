//! What automation asks the operating system: is there a network, and how
//! much space is free. Behind a trait so tests can simulate both.

use std::path::Path;

pub trait SystemProbe: Send + Sync {
    /// A non-loopback network interface with an address is up. No traffic
    /// is sent (no "phone home" connectivity checks); a dead connection
    /// behind a live interface shows up as transient download errors,
    /// which the retry backoff handles.
    fn online(&self) -> bool;
    /// Free bytes on the disk holding `path` (or its nearest existing
    /// parent), if it can be determined.
    fn free_space(&self, path: &Path) -> Option<u64>;
}

#[derive(Debug, Default, Clone, Copy)]
pub struct OsSystemProbe;

impl SystemProbe for OsSystemProbe {
    fn online(&self) -> bool {
        match if_addrs::get_if_addrs() {
            Ok(ifaces) => ifaces.iter().any(|i| {
                !i.is_loopback()
                    && match i.ip() {
                        std::net::IpAddr::V4(v4) => !v4.is_link_local() && !v4.is_unspecified(),
                        std::net::IpAddr::V6(v6) => {
                            !v6.is_unspecified() && (v6.segments()[0] & 0xffc0) != 0xfe80
                        }
                    }
            }),
            // Can't tell: don't hold downloads on a guess.
            Err(_) => true,
        }
    }

    fn free_space(&self, path: &Path) -> Option<u64> {
        let existing = path.ancestors().find(|p| p.exists())?;
        fs4::available_space(existing).ok()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reports_free_space_for_missing_subfolders() {
        let dir = tempfile::tempdir().unwrap();
        let free = OsSystemProbe.free_space(&dir.path().join("not/yet/created"));
        assert!(free.is_some_and(|b| b > 0));
    }
}
