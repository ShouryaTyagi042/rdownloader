use crate::download::DownloadId;
use crate::engine::EngineError;
use crate::task::InvalidTransition;
use crate::validation::ValidationError;

/// Every failure the core can report. Callers match on the variant rather
/// than parsing messages.
#[derive(Debug, thiserror::Error)]
pub enum CoreError {
    #[error("database error: {0}")]
    Database(#[from] sqlx::Error),

    #[error("database migration failed: {0}")]
    Migration(#[from] sqlx::migrate::MigrateError),

    #[error("stored data is inconsistent: {0}")]
    Corrupt(String),

    #[error("setting `{key}` holds a value of the wrong shape: {source}")]
    SettingDecode {
        key: String,
        #[source]
        source: serde_json::Error,
    },

    #[error("setting `{key}` could not be encoded: {source}")]
    SettingEncode {
        key: String,
        #[source]
        source: serde_json::Error,
    },

    #[error(transparent)]
    InvalidTransition(#[from] InvalidTransition),

    #[error(transparent)]
    Validation(#[from] ValidationError),

    #[error("download {0} does not exist")]
    NotFound(DownloadId),

    #[error("playlist {0} does not exist")]
    PlaylistNotFound(String),

    #[error("this link isn't a playlist")]
    NotAPlaylist,

    #[error("{}", .0.message)]
    Duplicate(crate::download::DuplicateInfo),

    #[error(transparent)]
    Engine(#[from] EngineError),

    #[error(transparent)]
    Extraction(#[from] crate::media::ExtractionError),

    #[error("the file is no longer at {}", .0.display())]
    FileMissing(std::path::PathBuf),
}

pub type Result<T, E = CoreError> = std::result::Result<T, E>;
