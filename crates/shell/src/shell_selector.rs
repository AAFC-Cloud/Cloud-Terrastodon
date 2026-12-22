/// A field or index borrows existing data. A call produces a new typed value.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ShellSelector<'a> {
    Field(&'a str),
    Call(&'a str),
}

impl ShellSelector<'_> {
    pub fn arguments(self) -> Vec<String> {
        match self {
            Self::Field(key) => vec!["select".to_owned(), "--".to_owned(), key.to_owned()],
            Self::Call(name) => vec!["call".to_owned(), name.to_owned()],
        }
    }
}
