use std::fmt;

use serde::{Deserialize, Serialize};
use ts_rs::TS;

/// Lifecycle state of a download task, independent of the engine running it.
///
/// ```text
/// queued → extracting → downloading → processing → completed
/// ```
/// plus `paused`, `failed` and `cancelled`. Allowed moves are defined in
/// [`TaskStatus::can_transition_to`]; anything else is an error.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, TS, sqlx::Type)]
#[serde(rename_all = "camelCase")]
#[sqlx(type_name = "TEXT", rename_all = "lowercase")]
#[ts(export)]
pub enum TaskStatus {
    Queued,
    Extracting,
    Downloading,
    Processing,
    Completed,
    Paused,
    Failed,
    Cancelled,
}

impl TaskStatus {
    pub const ALL: [Self; 8] = [
        Self::Queued,
        Self::Extracting,
        Self::Downloading,
        Self::Processing,
        Self::Completed,
        Self::Paused,
        Self::Failed,
        Self::Cancelled,
    ];

    /// Stable lowercase name, used for storage and logs.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Queued => "queued",
            Self::Extracting => "extracting",
            Self::Downloading => "downloading",
            Self::Processing => "processing",
            Self::Completed => "completed",
            Self::Paused => "paused",
            Self::Failed => "failed",
            Self::Cancelled => "cancelled",
        }
    }

    /// `completed` and `cancelled` never change again. `failed` is not
    /// terminal because it can be retried.
    #[must_use]
    pub const fn is_terminal(self) -> bool {
        matches!(self, Self::Completed | Self::Cancelled)
    }

    /// The transition table. Direct downloads skip `extracting`, and
    /// `processing` only happens when post-processing is needed, so both are
    /// optional steps rather than mandatory stops. `extracting`/`downloading`
    /// (and `processing`) may fall back to `queued` when an engine restarts and the download is
    /// resubmitted.
    #[must_use]
    pub const fn can_transition_to(self, next: Self) -> bool {
        use TaskStatus::{
            Cancelled, Completed, Downloading, Extracting, Failed, Paused, Processing, Queued,
        };
        matches!(
            (self, next),
            (
                Queued,
                Extracting | Downloading | Paused | Failed | Cancelled
            ) | (
                Extracting,
                Queued | Downloading | Paused | Failed | Cancelled
            ) | (
                Downloading,
                Queued | Processing | Completed | Paused | Failed | Cancelled
            ) | (Processing, Queued | Completed | Failed | Cancelled)
                | (
                    Paused,
                    Queued | Extracting | Downloading | Failed | Cancelled
                )
                | (Failed, Queued)
        )
    }

    /// Validates and performs a transition.
    pub fn transition(self, next: Self) -> Result<Self, InvalidTransition> {
        if self.can_transition_to(next) {
            Ok(next)
        } else {
            Err(InvalidTransition {
                from: self,
                to: next,
            })
        }
    }
}

impl fmt::Display for TaskStatus {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// A state change the lifecycle does not allow.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
#[error("invalid task transition: {from} → {to}")]
pub struct InvalidTransition {
    pub from: TaskStatus,
    pub to: TaskStatus,
}

#[cfg(test)]
mod tests {
    use super::TaskStatus::{
        self, Cancelled, Completed, Downloading, Extracting, Failed, Paused, Processing, Queued,
    };

    /// The full table written out by hand, independent of the `matches!`
    /// in the implementation, so a typo in either one fails the test.
    const ALLOWED: &[(TaskStatus, TaskStatus)] = &[
        (Queued, Extracting),
        (Queued, Downloading),
        (Queued, Paused),
        (Queued, Failed),
        (Queued, Cancelled),
        (Extracting, Queued),
        (Extracting, Downloading),
        (Extracting, Paused),
        (Extracting, Failed),
        (Extracting, Cancelled),
        (Downloading, Queued),
        (Downloading, Processing),
        (Downloading, Completed),
        (Downloading, Paused),
        (Downloading, Failed),
        (Downloading, Cancelled),
        (Processing, Queued),
        (Processing, Completed),
        (Processing, Failed),
        (Processing, Cancelled),
        (Paused, Queued),
        (Paused, Extracting),
        (Paused, Downloading),
        (Paused, Failed),
        (Paused, Cancelled),
        (Failed, Queued),
    ];

    #[test]
    fn every_pair_matches_the_table() {
        for from in TaskStatus::ALL {
            for to in TaskStatus::ALL {
                let expected = ALLOWED.contains(&(from, to));
                assert_eq!(
                    from.can_transition_to(to),
                    expected,
                    "{from} → {to} should be {}",
                    if expected { "allowed" } else { "rejected" }
                );
            }
        }
    }

    #[test]
    fn terminal_states_have_no_exits() {
        for from in TaskStatus::ALL.into_iter().filter(|s| s.is_terminal()) {
            for to in TaskStatus::ALL {
                assert!(
                    !from.can_transition_to(to),
                    "{from} is terminal but allows → {to}"
                );
            }
        }
    }

    #[test]
    fn self_transitions_are_rejected() {
        for status in TaskStatus::ALL {
            assert!(!status.can_transition_to(status));
        }
    }

    #[test]
    fn transition_reports_both_ends_on_error() {
        let err = Completed.transition(Downloading).unwrap_err();
        assert_eq!(err.from, Completed);
        assert_eq!(err.to, Downloading);
        assert_eq!(
            err.to_string(),
            "invalid task transition: completed → downloading"
        );
    }

    #[test]
    fn retry_path_goes_back_through_queue() {
        let status = Failed.transition(Queued).unwrap();
        assert_eq!(status.transition(Downloading), Ok(Downloading));
    }

    #[test]
    fn serialises_as_camel_case_string() {
        assert_eq!(
            serde_json::to_string(&Downloading).unwrap(),
            r#""downloading""#
        );
        let back: TaskStatus = serde_json::from_str(r#""cancelled""#).unwrap();
        assert_eq!(back, Cancelled);
    }

    #[test]
    fn as_str_matches_serde_name() {
        for status in TaskStatus::ALL {
            let json = serde_json::to_string(&status).unwrap();
            assert_eq!(json.trim_matches('"'), status.as_str());
        }
    }
}
