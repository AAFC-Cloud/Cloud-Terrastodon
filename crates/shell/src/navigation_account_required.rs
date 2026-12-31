use std::fmt;

/// A syntactically valid location that cannot become durable until its
/// account alias has been resolved in the requested namespace.
#[derive(Debug)]
pub(crate) struct NavigationAccountRequired;

impl fmt::Display for NavigationAccountRequired {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Replace the account alias with an account ID")
    }
}
impl std::error::Error for NavigationAccountRequired {}
