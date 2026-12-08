use std::error::Error;
use std::fmt;

/// A call was denied by policy or exceeded the contract approved by its caller.
#[derive(Debug)]
pub struct InvocationDenied(String);

impl InvocationDenied {
    pub fn new(reason: String) -> Self {
        Self(reason)
    }
}

impl fmt::Display for InvocationDenied {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.0)
    }
}

impl Error for InvocationDenied {}
