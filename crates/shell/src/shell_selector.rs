/// A field or index borrows existing data. A call produces a new typed value.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ShellSelector<'a> {
    Field(&'a str),
    Call(&'a str),
}
