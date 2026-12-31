use crate::NavigationAddress;
use facet::Facet;

#[derive(Clone, Copy, Debug, Eq, Facet, PartialEq)]
#[facet(rename_all = "kebab-case")]
#[repr(u8)]
pub enum FavoriteFormat {
    Cli,
    PortalUrl,
}

impl FavoriteFormat {
    pub fn of(address: &NavigationAddress) -> Self {
        match address {
            NavigationAddress::Portal(_) => Self::PortalUrl,
            _ => Self::Cli,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Cli => "CLI",
            Self::PortalUrl => "Portal URL",
        }
    }
}
