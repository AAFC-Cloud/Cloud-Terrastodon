/// One shell argument or an unquoted pipeline separator.
pub(crate) enum ShellToken {
    Literal(String),
    Pipe,
}
