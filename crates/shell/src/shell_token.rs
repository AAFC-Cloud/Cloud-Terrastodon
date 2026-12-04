/// One shell argument, row splat, structured literal, or pipeline separator.
pub(crate) enum ShellToken {
    Literal(String),
    Splat(String),
    Block(String),
    Array(String),
    Pipe,
}
