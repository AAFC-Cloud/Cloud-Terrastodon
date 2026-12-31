/// The changes which require an explicit review of a library snapshot.
#[derive(Clone, Copy, Eq, PartialEq)]
pub(crate) enum FavoriteOperation {
    Sort,
    Duplicates,
    Import,
    Export,
}

impl FavoriteOperation {
    pub fn label(self) -> &'static str {
        match self {
            Self::Sort => "Sort by name",
            Self::Duplicates => "Remove duplicates",
            Self::Import => "Import favorites",
            Self::Export => "Export favorites",
        }
    }

    pub fn uses_file(self) -> bool {
        matches!(self, Self::Import | Self::Export)
    }
}
