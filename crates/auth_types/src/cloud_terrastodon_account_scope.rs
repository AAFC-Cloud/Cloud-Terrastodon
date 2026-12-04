use crate::AuthenticationSelection;
use crate::CloudTerrastodonAccountAlias;
use crate::CloudTerrastodonAccountArgument;
use crate::CloudTerrastodonAccountId;
use crate::CloudTerrastodonAccountNamespace;
use crate::CloudTerrastodonAccountProfile;
use cloud_terrastodon_azure_types::AzureTenantId;
use eyre::Result;
use eyre::ensure;

/// The one account and service namespace visible to a scoped invocation.
///
/// Selectors are checked against this identity before consulting a provider,
/// so a rejected selector does not reveal whether it exists elsewhere.
#[derive(Debug, Clone, Eq, PartialEq)]
pub struct CloudTerrastodonAccountScope {
    account_id: CloudTerrastodonAccountId,
    alias: CloudTerrastodonAccountAlias,
    namespace: CloudTerrastodonAccountNamespace,
}

impl From<&CloudTerrastodonAccountProfile> for CloudTerrastodonAccountScope {
    fn from(profile: &CloudTerrastodonAccountProfile) -> Self {
        Self {
            account_id: profile.id,
            alias: profile.alias.clone(),
            namespace: profile.namespace.clone(),
        }
    }
}

impl CloudTerrastodonAccountScope {
    pub const fn account_id(&self) -> CloudTerrastodonAccountId {
        self.account_id
    }

    pub const fn namespace(&self) -> &CloudTerrastodonAccountNamespace {
        &self.namespace
    }

    pub const fn tenant_id(&self) -> Option<AzureTenantId> {
        match &self.namespace {
            CloudTerrastodonAccountNamespace::Entra { tenant_id } => Some(*tenant_id),
            _ => None,
        }
    }

    /// Check a candidate ID or alias without resolving the global catalogue.
    pub fn validate_argument(&self, account: &CloudTerrastodonAccountArgument) -> Result<()> {
        let matches = match account {
            CloudTerrastodonAccountArgument::Id(id) => *id == self.account_id,
            CloudTerrastodonAccountArgument::Alias(alias) => *alias == self.alias,
        };
        ensure!(matches, "account is unavailable in demo mode");
        Ok(())
    }

    /// Check an already resolved selection before provider or cache admission.
    pub fn validate_selection(&self, selection: AuthenticationSelection) -> Result<()> {
        let Some(account_id) = selection.account_id() else {
            // The window still needs unauthenticated operations such as local Ollama.
            return Ok(());
        };
        let namespace_matches = match (selection, &self.namespace) {
            (
                AuthenticationSelection::AzureBearer(selection),
                CloudTerrastodonAccountNamespace::Entra { tenant_id },
            ) => selection.tenant_id == *tenant_id,
            (
                AuthenticationSelection::AzureDevOpsPersonalAccessToken { .. },
                CloudTerrastodonAccountNamespace::AzureDevOps { .. },
            )
            | (
                AuthenticationSelection::Gitea { .. },
                CloudTerrastodonAccountNamespace::Gitea { .. },
            )
            | (
                AuthenticationSelection::BmcHelix { .. }
                | AuthenticationSelection::BmcHelixInnovationSuite { .. },
                CloudTerrastodonAccountNamespace::BmcHelix { .. },
            ) => true,
            _ => false,
        };
        ensure!(
            account_id == self.account_id && namespace_matches,
            "account is unavailable in demo mode"
        );
        Ok(())
    }
}
