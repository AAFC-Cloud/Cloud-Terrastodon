use crate::EntraDirectoryObjectUser;
use crate::EntraUserAddressResolutionStatus;
use crate::UserPrincipalName;
use facet::Facet;
use std::sync::Arc;

/// The address examined and any matching users in the selected Entra directory.
///
/// A successful lookup can report no match or several matches. A transport or
/// authorization failure is still an operation error.
#[derive(Clone, Debug, Eq, PartialEq, Facet)]
pub struct EntraUserAddressResolution {
    pub address: UserPrincipalName,
    // Keep these fields together so the status always describes the match count.
    status: EntraUserAddressResolutionStatus,
    matches: Vec<Arc<EntraDirectoryObjectUser>>,
}

impl EntraUserAddressResolution {
    pub fn from_matches(
        address: UserPrincipalName,
        matches: Vec<Arc<EntraDirectoryObjectUser>>,
    ) -> Self {
        let status = match matches.len() {
            0 => EntraUserAddressResolutionStatus::Unresolved,
            1 => EntraUserAddressResolutionStatus::Matched,
            _ => EntraUserAddressResolutionStatus::Ambiguous,
        };
        Self {
            address,
            status,
            matches,
        }
    }

    pub fn status(&self) -> EntraUserAddressResolutionStatus {
        self.status
    }
}

cloud_terrastodon_registry::register_thing!(EntraUserAddressResolution);
