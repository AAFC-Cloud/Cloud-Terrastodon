/// One shell argument, row splat, structured literal, pipeline, or statement separator.
#[derive(Clone)]
pub(crate) enum ShellToken {
    Literal(String),
    Splat(String),
    Block(String),
    Array(String),
    Pipe,
    Semicolon,
}
