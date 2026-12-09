use cloud_terrastodon_azure::EntraUser;
use cloud_terrastodon_azure::EntraUserDetails;
use facet::Facet;
use std::sync::Arc;

/// Output of showing either summary or deep Entra user attributes.
#[derive(Debug, Clone, Facet)]
#[facet(untagged)]
#[repr(u8)]
pub enum AzureEntraUserShowOutput {
    Summary(Arc<EntraUser>),
    Deep(Arc<EntraUserDetails>),
}

cloud_terrastodon_registry::register_thing!(AzureEntraUserShowOutput);
