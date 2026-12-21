use std::error::Error;
use std::fmt;

/// A call was denied by policy or exceeded the contract approved by its caller.
#[derive(Debug)]
pub enum InvocationDenied {
    Denied(String),
    /// Interactive admission is pending. An automatic run can yield to the
    /// editor without converting this into a failed cell result.
    ApprovalRequired(String),
}

impl InvocationDenied {
    pub fn new(reason: String) -> Self {
        Self::Denied(reason)
    }

    pub fn approval_required(reason: String) -> Self {
        Self::ApprovalRequired(reason)
    }

    pub fn is_approval_required(&self) -> bool {
        matches!(self, Self::ApprovalRequired(_))
    }
}

impl fmt::Display for InvocationDenied {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Denied(reason) | Self::ApprovalRequired(reason) => formatter.write_str(reason),
        }
    }
}

impl Error for InvocationDenied {}
