use arbitrary::Arbitrary;
use cloud_terrastodon_auth_types::AuthSource;
use cloud_terrastodon_auth_types::AzureBearerAuthenticationSelection;
use cloud_terrastodon_azure::AzureTenantArgument;
use cloud_terrastodon_azure::AzureTenantArgumentExt;
use cloud_terrastodon_azure::AzureTenantId;
use cloud_terrastodon_azure::get_tracked_tenant;
use cloud_terrastodon_azure::list_tracked_tenant_aliases_for;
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

/// Select and validate the account, tenant, and credential mechanism for Azure commands.
/// Resolution produces serializable request metadata; execution acquires credentials.
#[derive(Debug, Clone, Default, Facet, Arbitrary)]
pub struct AzureAuthenticationArgs {
    /// Tenant ID or tracked alias.
    /// Omit to use the selected account's tenant, or the configured default if no account is given.
    #[facet(figue::named)]
    pub tenant: Option<AzureTenantArgument<'static>>,

    /// Account ID or alias. Use --tenant to disambiguate aliases shared across tenants.
    /// Omit to use the configured account default for the selected tenant.
    #[facet(figue::named)]
    pub account: Option<CloudTerrastodonAccountArgument>,

    /// Override the account's preferred authentication source; auto uses that preference.
    #[facet(figue::named, default)]
    pub auth_source: AuthSource,
}

cloud_terrastodon_registry::register_thing!(AzureAuthenticationArgs);

#[linkme::distributed_slice(CONTRACT_REGISTRATION_POINTS)]
static EXPLICIT_IDENTITY: ContractRegistration =
    ContractRegistration::of::<AzureAuthenticationArgs, _>(
        &AgentArgumentRule {
            check: |rules, arguments| {
                if rules.azure_explicit_identity {
                    let arguments = arguments.get::<AzureAuthenticationArgs>()?;
                    ensure!(
                        arguments.tenant.is_some(),
                        "agent Azure commands require an explicit --tenant"
                    );
                    ensure!(
                        arguments.account.is_some(),
                        "agent Azure commands require an explicit --account"
                    );
                }
                Ok(())
            },
        },
        RegistrationSite::new(file!(), line!()),
    );

impl AzureAuthenticationArgs {
    /// Pin the resolved Azure bearer identity for command approval.
    pub async fn pin_authentication_scope(
        &mut self,
        executor: &CloudTerrastodonExecutor,
    ) -> Result<ResolvedAuthenticationScope> {
        let authentication = self.resolve(executor).await?;
        *self = authentication.into();
        Ok(ResolvedAuthenticationScope::Azure(authentication))
    }

    /// Resolve the explicit tenant, named account's tenant, or configured default.
    /// This works for commands that only need the tenant and do not authenticate.
    pub async fn resolve_tenant_id(
        &self,
        executor: &CloudTerrastodonExecutor,
    ) -> Result<AzureTenantId> {
        if let Some(scope) = executor.account_scope()
            && let Some(account) = &self.account
        {
            scope.validate_argument(account)?;
        }
        if self.tenant.is_none()
            && let Some(account) = &self.account
        {
            return Ok(executor
                .resolve_azure_account_authentication(account, AuthSource::Auto)?
                .tenant_id);
        }
        Self::resolve_tenant_argument(&self.tenant, executor).await
    }

    pub(crate) async fn resolve_tenant_argument(
        tenant: &Option<AzureTenantArgument<'_>>,
        executor: &CloudTerrastodonExecutor,
    ) -> Result<AzureTenantId> {
        let Some(scope) = executor.account_scope() else {
            return tenant.resolve(executor.cancellation()).await;
        };
        let Some(scoped_tenant) = scope.tenant_id() else {
            eyre::bail!("tenant is unavailable in demo mode");
        };
        let matches = match tenant {
            None => true,
            Some(AzureTenantArgument::Id(id)) => *id.as_ref() == scoped_tenant,
            Some(AzureTenantArgument::Alias(alias)) => {
                // Global alias lookup can disclose other tenants through
                // ambiguity errors. Read only the selected tenant's aliases.
                executor
                    .cancellation()
                    .cancellable_scope(|_| async {
                        eyre::Ok(
                            scoped_tenant.to_string().contains(alias.as_str())
                                || (get_tracked_tenant(scoped_tenant).await?.is_some()
                                    && list_tracked_tenant_aliases_for(scoped_tenant)
                                        .await?
                                        .contains(alias.as_ref())),
                        )
                    })
                    .await?
            }
        };
        ensure!(matches, "tenant is unavailable in demo mode");
        Ok(scoped_tenant)
    }

    pub async fn resolve(
        &self,
        executor: &CloudTerrastodonExecutor,
    ) -> Result<AzureBearerAuthenticationSelection> {
        executor.check_agent_arguments(Peek::new(self))?;
        ensure!(
            self.auth_source != AuthSource::None,
            "authentication is disabled by auth source none"
        );
        ensure!(
            self.auth_source != AuthSource::PersonalAccessToken,
            "Azure authentication does not support personal access tokens"
        );
        if self.tenant.is_none()
            && let Some(account) = &self.account
        {
            return executor.resolve_azure_account_authentication(account, self.auth_source);
        }
        let tenant_id = self.resolve_tenant_id(executor).await?;
        let account = self.account.as_ref().map(ToString::to_string);
        executor.resolve_azure_authentication(tenant_id, account.as_deref(), self.auth_source)
    }
}

impl From<AzureBearerAuthenticationSelection> for AzureAuthenticationArgs {
    fn from(selection: AzureBearerAuthenticationSelection) -> Self {
        Self {
            tenant: Some(selection.tenant_id.into()),
            account: Some(CloudTerrastodonAccountArgument::Id(selection.account_id)),
            auth_source: selection.auth_source.into(),
        }
    }
}
