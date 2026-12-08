use crate::ParsedCliFamily;

/// Arguments parsed from the host schema and its registered top-level mounts.
#[derive(Debug)]
pub struct ParsedCli<C> {
    pub host: C,
    pub family: Option<ParsedCliFamily>,
}
