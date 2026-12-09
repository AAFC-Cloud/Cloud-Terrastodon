use super::arena_query_context::ArenaQueryContextError;
use cloud_terrastodon_command::CancellationError;
use cloud_terrastodon_execution::InvocationDenied;
use std::error::Error;
use std::fmt;
use std::path::PathBuf;

#[derive(Debug)]
pub(crate) enum ProduceJsonError {
    Cancelled(CancellationError),
    Denied(InvocationDenied),
    Query(ArenaQueryContextError),
    Io {
        path: PathBuf,
        operation: &'static str,
        source: std::io::Error,
    },
}

impl fmt::Display for ProduceJsonError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Cancelled(error) => error.fmt(formatter),
            Self::Denied(error) => error.fmt(formatter),
            Self::Query(error) => error.fmt(formatter),
            Self::Io {
                path,
                operation,
                source,
            } => write!(
                formatter,
                "could not {operation} {}: {source}",
                path.display()
            ),
        }
    }
}

impl Error for ProduceJsonError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::Cancelled(error) => Some(error),
            Self::Denied(error) => Some(error),
            Self::Query(error) => Some(error),
            Self::Io { source, .. } => Some(source),
        }
    }
}

impl From<ArenaQueryContextError> for ProduceJsonError {
    fn from(value: ArenaQueryContextError) -> Self {
        Self::Query(value)
    }
}

impl From<CancellationError> for ProduceJsonError {
    fn from(value: CancellationError) -> Self {
        Self::Cancelled(value)
    }
}

impl From<InvocationDenied> for ProduceJsonError {
    fn from(error: InvocationDenied) -> Self {
        Self::Denied(error)
    }
}

impl From<eyre::Report> for ProduceJsonError {
    fn from(report: eyre::Report) -> Self {
        let report = match report.downcast::<CancellationError>() {
            Ok(error) => return Self::Cancelled(error),
            Err(report) => report,
        };
        let report = match report.downcast::<InvocationDenied>() {
            Ok(error) => return Self::Denied(error),
            Err(report) => report,
        };
        let report = match report.downcast::<ArenaQueryContextError>() {
            Ok(error) => return Self::Query(error),
            Err(report) => report,
        };
        let source: Box<dyn std::error::Error + Send + Sync> = report.into();
        Self::Io {
            path: PathBuf::new(),
            operation: "execute",
            source: std::io::Error::other(source),
        }
    }
}
