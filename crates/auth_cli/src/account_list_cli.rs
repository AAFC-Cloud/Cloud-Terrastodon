use cloud_terrastodon_app::CliOutput;
use cloud_terrastodon_auth::CloudTerrastodonAccountCatalogue;
use cloud_terrastodon_auth::CloudTerrastodonAccountStore;
use cloud_terrastodon_auth_types::CloudTerrastodonAccountProfile;
use eyre::Result;
use facet::Facet;
use facet::Shape;
use teamy_cancellation::CancellationScope;

/// List account profiles, configured defaults, and per-server Helix sign-in status.
#[derive(Debug, Facet)]
pub struct AccountListArgs {}

impl AccountListArgs {
    /// Describe the full catalogue and the account profiles used by collection operations.
    pub fn static_source_shape(&self) -> (&'static Shape, &'static Shape) {
        (
            CloudTerrastodonAccountCatalogue::SHAPE,
            <Vec<CloudTerrastodonAccountProfile>>::SHAPE,
        )
    }

    pub async fn invoke(self, _cancellation: &CancellationScope) -> Result<CliOutput> {
        Ok(CliOutput::facet_with_pipeline_rows(
            CloudTerrastodonAccountStore::configured().load()?,
            |catalogue| &catalogue.accounts,
        ))
    }
}

cloud_terrastodon_registry::register_agent_command!(AccountListArgs, ask_by_default: true);
