//! `thumb://localhost/<download-id>.jpg` serves generated library
//! thumbnails. The URL carries only a download id (validated as a UUID), so
//! the webview can never ask for an arbitrary file.

use rdownloader_core::download::DownloadId;
use tauri::http::{Response, StatusCode, header};
use tauri::{Manager, Runtime, UriSchemeContext, UriSchemeResponder};

use crate::state::AppState;

pub const SCHEME: &str = "thumb";

/// The download id in a thumbnail URL path (`/<uuid>.jpg`).
#[must_use]
pub fn id_from_path(path: &str) -> Option<DownloadId> {
    let name = path.strip_prefix('/').unwrap_or(path);
    let id = name.strip_suffix(".jpg")?;
    (id.len() == 36).then_some(())?;
    id.parse().ok()
}

fn status(code: StatusCode) -> Response<Vec<u8>> {
    Response::builder()
        .status(code)
        .body(Vec::new())
        .unwrap_or_default()
}

// The signature is fixed by `register_asynchronous_uri_scheme_protocol`.
#[allow(clippy::needless_pass_by_value)]
pub fn handle<R: Runtime>(
    ctx: UriSchemeContext<'_, R>,
    request: tauri::http::Request<Vec<u8>>,
    responder: UriSchemeResponder,
) {
    let app = ctx.app_handle().clone();
    let path = request.uri().path().to_owned();
    tauri::async_runtime::spawn(async move {
        let Some(id) = id_from_path(&path) else {
            return responder.respond(status(StatusCode::BAD_REQUEST));
        };
        let Some(state) = app.try_state::<AppState>() else {
            return responder.respond(status(StatusCode::SERVICE_UNAVAILABLE));
        };
        match tokio::fs::read(state.library.thumbnail_path(id)).await {
            Ok(bytes) => responder.respond(
                Response::builder()
                    .header(header::CONTENT_TYPE, "image/jpeg")
                    .header(header::CACHE_CONTROL, "max-age=3600")
                    .body(bytes)
                    .unwrap_or_default(),
            ),
            Err(_) => responder.respond(status(StatusCode::NOT_FOUND)),
        }
    });
}

#[cfg(test)]
mod tests {
    use super::id_from_path;

    #[test]
    fn only_bare_download_ids_are_accepted() {
        let id = "6f1c2a8e-3b4d-4e5f-9a0b-1c2d3e4f5a6b";
        assert_eq!(
            id_from_path(&format!("/{id}.jpg")).map(|i| i.to_string()),
            Some(id.into())
        );
        assert_eq!(id_from_path(&format!("/../{id}.jpg")), None);
        assert_eq!(id_from_path("/etc/passwd"), None);
        assert_eq!(id_from_path(&format!("/{id}.png")), None);
        assert_eq!(id_from_path(&format!("/{id}")), None);
    }
}
