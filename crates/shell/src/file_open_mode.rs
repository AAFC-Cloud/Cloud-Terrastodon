use cloud_terrastodon_execution::ResourceCapabilityRight as Right;
use facet::Facet;
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Facet)]
#[facet(rename_all = "kebab-case")]
#[repr(u8)]
pub enum FileOpenMode {
    #[default]
    Read,
    Write,
    CreateNew,
    Append,
}
impl FileOpenMode {
    pub(crate) fn rights(self) -> Vec<Right> {
        match self {
            Self::Read => vec![Right::Read, Right::Seek],
            Self::Write => vec![Right::Read, Right::Write, Right::Seek],
            Self::CreateNew => vec![Right::Read, Right::Write, Right::CreateNew, Right::Seek],
            Self::Append => vec![Right::Read, Right::Append, Right::Seek],
        }
    }
}
cloud_terrastodon_registry::register_thing!(FileOpenMode);
