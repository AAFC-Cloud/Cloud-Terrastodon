use std::fmt;

/// A fixed diagnostic safe to report even when the failing row is hidden.
#[derive(Debug)]
pub(crate) struct HiddenLogDenied;

impl fmt::Display for HiddenLogDenied {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Cannot log hidden content")
    }
}

impl std::error::Error for HiddenLogDenied {}
