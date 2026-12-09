use super::azure_pim_setup_client_id_output::AzurePimSetupClientIdOutput;
use super::azure_pim_setup_output::AzurePimSetupOutput;
use facet::Facet;

/// Result of PIM setup guidance, either explicit client-id guidance or verified discovery.
#[derive(Debug, Facet)]
#[facet(untagged)]
#[repr(u8)]
pub enum AzurePimSetupResult {
    ClientId(AzurePimSetupClientIdOutput),
    Discovered(AzurePimSetupOutput),
}

cloud_terrastodon_registry::register_thing!(AzurePimSetupResult);
