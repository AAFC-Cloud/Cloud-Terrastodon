use facet::Facet;
use figue::ToArgsError;
use std::ffi::OsString;

/// Reconstruct the arguments of a CLI leaf after binding its invocation.
pub trait CliCommandArguments {
    fn to_leaf_args(&self) -> Result<Vec<OsString>, ToArgsError>;
}

impl<T: Facet<'static>> CliCommandArguments for T {
    fn to_leaf_args(&self) -> Result<Vec<OsString>, ToArgsError> {
        figue::to_os_args(self)
    }
}
