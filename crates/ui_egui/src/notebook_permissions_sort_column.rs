/// Column used to sort the Notebook Permissions blade table.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Hash)]
pub(crate) enum NotebookPermissionsSortColumn {
    /// Sort by write/read effect paired with granted status so Granted Write permissions surface first.
    #[default]
    Effect,
    Granted,
    Principal,
    Source,
    Command,
}
