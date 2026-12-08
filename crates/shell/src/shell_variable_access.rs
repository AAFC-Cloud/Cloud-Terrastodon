use crate::ShellVariables;

/// The workspace access granted to one shell execution.
pub(crate) enum ShellVariableAccess<'a> {
    Unavailable,
    ReadOnly(&'a ShellVariables),
    Writable(&'a mut ShellVariables),
}

impl ShellVariableAccess<'_> {
    pub fn read(&self) -> Option<&ShellVariables> {
        match self {
            Self::Unavailable => None,
            Self::ReadOnly(variables) => Some(variables),
            Self::Writable(variables) => Some(variables),
        }
    }

    pub fn write(&mut self) -> Option<&mut ShellVariables> {
        match self {
            Self::Writable(variables) => Some(variables),
            Self::Unavailable | Self::ReadOnly(_) => None,
        }
    }

    pub(crate) fn reborrow(&mut self) -> ShellVariableAccess<'_> {
        match self {
            Self::Unavailable => ShellVariableAccess::Unavailable,
            Self::ReadOnly(variables) => ShellVariableAccess::ReadOnly(variables),
            Self::Writable(variables) => ShellVariableAccess::Writable(variables),
        }
    }
}
