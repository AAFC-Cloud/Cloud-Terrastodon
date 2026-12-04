use std::fmt;

/// The input or item selected from the active row scopes.
#[derive(Clone, Copy)]
pub(crate) enum ShellRowBinding {
    CurrentItem,
    Numbered(usize),
}

impl fmt::Display for ShellRowBinding {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::CurrentItem => formatter.write_str("$_"),
            Self::Numbered(index) => write!(formatter, "${index}"),
        }
    }
}
