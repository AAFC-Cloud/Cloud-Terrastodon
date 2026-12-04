use crate::ShellMappedEntry;
use facet_value::Value;

/// The contribution of one evaluated row to the operation's result.
pub(crate) enum ShellRowOutput {
    Value(Value),
    Entry(ShellMappedEntry),
    Excluded,
}
