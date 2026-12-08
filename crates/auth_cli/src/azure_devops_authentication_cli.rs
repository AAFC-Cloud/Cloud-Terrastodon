use crate::AzureAuthenticationArgs;
use cloud_terrastodon_auth_types::AuthSource;
use cloud_terrastodon_auth_types::AzureDevOpsAuthSelection;
use cloud_terrastodon_azure::AzureTenantArgument;
use cloud_terrastodon_azure_devops_types::AzureDevOpsOrganizationUrl;
use cloud_terrastodon_cli_types::CloudTerrastodonAccountArgument;
use cloud_terrastodon_execution::AgentArgumentRule;
use cloud_terrastodon_execution::CloudTerrastodonExecutor;
use cloud_terrastodon_execution::Peek;
use cloud_terrastodon_execution::ResolvedAuthenticationScope;
use cloud_terrastodon_registry::CONTRACT_REGISTRATION_POINTS;
use cloud_terrastodon_registry::ContractRegistration;
use cloud_terrastodon_registry::RegistrationSite;
use eyre::Result;
use eyre::ensure;
use facet::Facet;

/// Resolve CLI authentication preferences to an explicit request identity.
///
/// Entra accounts are scoped to tenants, and PAT accounts to organizations.
/// An explicit account can supply its tenant when the tenant flag is omitted.
#[derive(Debug, Clone, Default, Facet)]
pub struct AzureDevOpsAuthenticationArgs {
    /// Restrict Entra authentication to this tenant ID or tracked alias.
    #[facet(figue::named)]
    pub tenant: Option<AzureTenantArgument<'static>>,

    /// Account ID or alias. Use --tenant or an account ID to disambiguate shared aliases.
    /// Omission uses the explicitly configured default for the selected tenant or organization.
    #[facet(figue::named)]
    pub account: Option<CloudTerrastodonAccountArgument>,

    /// Override the account's preferred authentication source for this invocation.
    /// Auto uses that preference; unavailable mechanisms never fall back silently.
    #[facet(figue::named, default)]
    pub auth_source: AuthSource,
}

cloud_terrastodon_registry::register_thing!(AzureDevOpsAuthenticationArgs);

#[linkme::distributed_slice(CONTRACT_REGISTRATION_POINTS)]
static EXPLICIT_IDENTITY: ContractRegistration = ContractRegistration::of::<
    AzureDevOpsAuthenticationArgs,
    _,
>(
    &AgentArgumentRule {
        check: |rules, arguments| {
            if rules.azure_devops_explicit_identity {
                let arguments = arguments.get::<AzureDevOpsAuthenticationArgs>()?;
                ensure!(
                    arguments.account.is_some(),
                    "agent Azure DevOps commands require an explicit --account"
                );
                ensure!(
                    arguments.tenant.is_some()
                        || arguments.auth_source == AuthSource::PersonalAccessToken,
                    "agent Azure DevOps commands require an explicit --tenant or --auth-source pat"
                );
            }
            Ok(())
        },
    },
    RegistrationSite::new(file!(), line!()),
);

impl AzureDevOpsAuthenticationArgs {
    /// Pin the organization and resolved credential selection for command approval.
    pub async fn pin_authentication_scope(
        &mut self,
        organization: &AzureDevOpsOrganizationUrl,
        executor: &CloudTerrastodonExecutor,
    ) -> Result<ResolvedAuthenticationScope> {
        let authentication = self.resolve(organization, executor).await?;
        *self = authentication.into();
        Ok(ResolvedAuthenticationScope::AzureDevOps {
            organization: organization.clone(),
            authentication,
        })
    }

    /// Resolve non-secret account metadata without loading credentials or
    /// changing the executor. The request retains the resolved identity.
    pub async fn resolve(
        &self,
        organization: &AzureDevOpsOrganizationUrl,
        executor: &CloudTerrastodonExecutor,
    ) -> Result<AzureDevOpsAuthSelection> {
        executor.check_agent_arguments(Peek::new(self))?;
        ensure!(
            self.auth_source != AuthSource::None,
            "authentication is disabled by auth source none"
        );
        let tenant_id = match &self.tenant {
            Some(_) => {
                ensure!(
                    self.auth_source != AuthSource::PersonalAccessToken,
                    "PAT authentication cannot be combined with --tenant"
                );
                Some(
                    AzureAuthenticationArgs::resolve_tenant_argument(&self.tenant, executor)
                        .await?,
                )
            }
            None => {
                ensure!(
                    self.account.is_some()
                        || matches!(
                            self.auth_source,
                            AuthSource::Auto | AuthSource::PersonalAccessToken
                        ),
                    "bearer authentication requires an explicit tenant or account"
                );
                None
            }
        };
        let account = self.account.as_ref().map(ToString::to_string);
        executor.resolve_azure_devops_authentication(
            organization,
            tenant_id,
            account.as_deref(),
            self.auth_source,
        )
    }
}

impl From<AzureDevOpsAuthSelection> for AzureDevOpsAuthenticationArgs {
    fn from(selection: AzureDevOpsAuthSelection) -> Self {
        match selection {
            AzureDevOpsAuthSelection::Bearer(selection) => Self {
                tenant: Some(selection.tenant_id.into()),
                account: Some(CloudTerrastodonAccountArgument::Id(selection.account_id)),
                auth_source: selection.auth_source.into(),
            },
            AzureDevOpsAuthSelection::PersonalAccessToken { account_id } => Self {
                tenant: None,
                account: Some(CloudTerrastodonAccountArgument::Id(account_id)),
                auth_source: AuthSource::PersonalAccessToken,
            },
        }
    }
}
