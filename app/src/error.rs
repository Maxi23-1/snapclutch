use serde::Serialize;
use snapclutch_capture::CaptureError;
use snapclutch_sources::SourceError;

/// Fixed by `AppError` in `ui/src/lib/api.ts`, which has a text for each.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Kind {
    NotFound,
    Offline,
    Timeout,
    Blocked,
    Unsupported,
    NeedsTools,
    NotAllowed,
    NoEncoder,
    /// A program that this system needs is not there.
    Missing,
    DiskFull,
    Cancelled,
    NothingRecorded,
    CannotFit,
    /// A newer version of the app made it.
    TooNew,
    /// Something else has to end first.
    Busy,
    Other,
}

/// A failure the window can translate. `detail` is for people who look closer.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct AppError {
    pub kind: Kind,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub detail: Option<String>,
}

pub type Result<T> = std::result::Result<T, AppError>;

impl AppError {
    pub fn new(kind: Kind, detail: impl ToString) -> Self {
        Self {
            kind,
            detail: Some(detail.to_string()),
        }
    }

    pub fn not_found() -> Self {
        Kind::NotFound.into()
    }

    pub fn unsupported(detail: impl ToString) -> Self {
        Self::new(Kind::Unsupported, detail)
    }

    pub fn other(detail: impl ToString) -> Self {
        Self::new(Kind::Other, detail)
    }
}

impl From<Kind> for AppError {
    fn from(kind: Kind) -> Self {
        Self { kind, detail: None }
    }
}

impl From<CaptureError> for AppError {
    fn from(error: CaptureError) -> Self {
        match error {
            CaptureError::NotAllowed(what) => Self::new(Kind::NotAllowed, what),
            CaptureError::NoEncoder(why) => Self::new(Kind::NoEncoder, why),
            CaptureError::TargetGone => Kind::NotFound.into(),
            CaptureError::Missing(what) => Self::new(Kind::Missing, what),
            CaptureError::Other(what) => Self::other(what),
        }
    }
}

impl From<SourceError> for AppError {
    fn from(error: SourceError) -> Self {
        match error {
            SourceError::Offline => Kind::Offline.into(),
            SourceError::Timeout => Kind::Timeout.into(),
            SourceError::Blocked => Kind::Blocked.into(),
            SourceError::NotFound => Kind::NotFound.into(),
            SourceError::NeedsTools => Kind::NeedsTools.into(),
            SourceError::Unsupported(what) => Self::unsupported(what),
            other => Self::other(other),
        }
    }
}

impl From<std::io::Error> for AppError {
    fn from(error: std::io::Error) -> Self {
        use std::io::ErrorKind;
        match error.kind() {
            ErrorKind::NotFound => Self::not_found(),
            ErrorKind::StorageFull | ErrorKind::QuotaExceeded => Kind::DiskFull.into(),
            ErrorKind::PermissionDenied => Self::new(Kind::NotAllowed, error),
            _ => Self::other(error),
        }
    }
}

impl From<serde_json::Error> for AppError {
    fn from(error: serde_json::Error) -> Self {
        Self::unsupported(error)
    }
}

impl From<tauri::Error> for AppError {
    fn from(error: tauri::Error) -> Self {
        Self::other(error)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn errors_look_like_the_window_expects() {
        let json = |error: AppError| serde_json::to_string(&error).unwrap();
        assert_eq!(
            json(Kind::NothingRecorded.into()),
            r#"{"kind":"nothingRecorded"}"#
        );
        assert_eq!(
            json(CaptureError::NoEncoder("no".into()).into()),
            r#"{"kind":"noEncoder","detail":"no"}"#
        );
        let full = std::io::Error::from(std::io::ErrorKind::StorageFull);
        assert_eq!(AppError::from(full).kind, Kind::DiskFull);
    }
}
