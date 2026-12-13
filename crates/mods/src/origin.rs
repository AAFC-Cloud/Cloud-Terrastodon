use facet::Facet;
use std::path::PathBuf;

#[derive(Debug, Clone, Facet, PartialEq, Eq)]
#[repr(u8)]
pub enum Origin {
    BuiltIn,
    InPlace(PathBuf),
    Managed {
        source: PathBuf,
        executable: PathBuf,
    },
}

impl Origin {
    pub fn executable(&self) -> Option<&std::path::Path> {
        match self {
            Self::BuiltIn => None,
            Self::InPlace(path)
            | Self::Managed {
                executable: path, ..
            } => Some(path),
        }
    }
}
