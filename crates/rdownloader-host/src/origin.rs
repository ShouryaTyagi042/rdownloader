//! Which callers may start the host. Chrome already enforces the manifest's
//! `allowed_origins`; this check is defence in depth.

/// Development build of the extension (ID fixed by the manifest `key`).
pub const DEV_EXTENSION_ORIGIN: &str = "chrome-extension://aefohmbgmknbpeoekckkolagmokgddcc/";

/// Extra allowed origins, comma-separated (e.g. a Web Store build).
pub const ENV_ALLOWED_ORIGINS: &str = "RDOWNLOADER_ALLOWED_ORIGINS";

pub fn is_allowed(origin: Option<&str>) -> bool {
    let Some(origin) = origin else {
        return false;
    };
    if origin == DEV_EXTENSION_ORIGIN {
        return true;
    }
    std::env::var(ENV_ALLOWED_ORIGINS).is_ok_and(|list| {
        list.split(',')
            .map(str::trim)
            .any(|o| !o.is_empty() && o == origin)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_known_origins_are_allowed() {
        assert!(is_allowed(Some(DEV_EXTENSION_ORIGIN)));
        assert!(!is_allowed(None));
        assert!(!is_allowed(Some("chrome-extension://someoneelse/")));
        assert!(!is_allowed(Some("https://evil.example/")));
    }
}
