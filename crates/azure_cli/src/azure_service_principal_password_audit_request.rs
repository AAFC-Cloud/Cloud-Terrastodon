use crate::AzureAuditFinding;
use crate::AzureAuditPasswordCredentialStatus;
use arbitrary::Arbitrary;
use cloud_terrastodon_auth_types::AzureBearerAuthenticationSelection;
use cloud_terrastodon_azure::EntraPrincipalCollection;
use cloud_terrastodon_azure::EntraPrincipalListRequest;
use cloud_terrastodon_cache::CacheInvalidationKeys;
use cloud_terrastodon_cache::CacheKey;
use cloud_terrastodon_command::CancellationScope;
use cloud_terrastodon_execution::CloudTerrastodonExecutor;
use cloud_terrastodon_execution::ExecutableRequest;
use cloud_terrastodon_execution::ExecutionFuture;
use cloud_terrastodon_execution::Operation;
use cloud_terrastodon_execution::Peek;
use cloud_terrastodon_execution::action_subspace_ref;
use cloud_terrastodon_registry::ActionSubspaceSpec;
use cloud_terrastodon_registry::SingleActionSubspace;
use facet::Facet;
use facet::Shape;
use jiff::Timestamp;

/// Check service-principal password expiry against the existing 30-day policy.
#[derive(Debug, Arbitrary, Facet)]
pub struct AzureServicePrincipalPasswordAuditRequest {
    pub authentication: AzureBearerAuthenticationSelection,
    pub observed_at: Timestamp,
}

impl CacheInvalidationKeys for AzureServicePrincipalPasswordAuditRequest {
    fn cache_keys_to_invalidate(&self) -> eyre::Result<Vec<CacheKey>> {
        EntraPrincipalListRequest {
            authentication: self.authentication,
        }
        .cache_keys_to_invalidate()
    }
}

impl AzureServicePrincipalPasswordAuditRequest {
    pub fn evaluate(
        principals: &EntraPrincipalCollection,
        now: Timestamp,
        cancellation: &CancellationScope,
    ) -> eyre::Result<Vec<AzureAuditFinding>> {
        let mut findings = Vec::new();
        for principal in principals
            .values()
            .filter_map(|principal| principal.as_service_principal())
        {
            cancellation.bail_if_cancelled()?;
            let replacement = principal
                .password_credentials
                .iter()
                .any(|password| password.end_date_time.duration_since(now).as_hours() / 24 > 30);
            for password in &principal.password_credentials {
                let days_until_expiry = password.end_date_time.duration_since(now).as_hours() / 24;
                let status = if days_until_expiry < 0 && !replacement {
                    AzureAuditPasswordCredentialStatus::ExpiredWithoutReplacement
                } else if days_until_expiry < 30 && !replacement {
                    AzureAuditPasswordCredentialStatus::ExpiringWithoutReplacement
                } else if days_until_expiry < 0 && replacement {
                    AzureAuditPasswordCredentialStatus::ExpiredWithReplacement
                } else {
                    continue;
                };
                findings.push(AzureAuditFinding::ServicePrincipalPassword {
                    principal_id: principal.id,
                    principal_name: principal.display_name.clone(),
                    password_cred_end_date: password.end_date_time,
                    days_until_expiry,
                    status,
                });
            }
        }
        Ok(findings)
    }
}

impl Operation for AzureServicePrincipalPasswordAuditRequest {
    type Subspace = SingleActionSubspace;
    type Output = Vec<AzureAuditFinding>;
    type Error = eyre::Report;

    const OPERATION_SHAPE: &'static Shape = <Self as Facet<'_>>::SHAPE;

    fn inspect_arguments<F, R>(&self, inspect: F) -> R
    where
        F: FnOnce(Peek<'_, '_>) -> R,
    {
        inspect(Peek::new(self))
    }

    fn subspace(&self) -> Self::Subspace {
        SingleActionSubspace::Default
    }

    fn subspace_spec(_subspace: Self::Subspace) -> ActionSubspaceSpec {
        ActionSubspaceSpec::new(
            &[],
            [action_subspace_ref::<EntraPrincipalListRequest>(
                SingleActionSubspace::Default,
            )],
        )
    }

    fn invoke<'a>(self, executor: CloudTerrastodonExecutor) -> ExecutionFuture<'a, Self::Output>
    where
        Self: 'a,
    {
        Box::pin(async move {
            let executor = executor.with_authentication_lease(&self.authentication.into())?;
            let principals = EntraPrincipalListRequest {
                authentication: self.authentication,
            }
            .execute(&executor)
            .await?;
            Self::evaluate(&principals, self.observed_at, executor.cancellation())
        })
    }
}

cloud_terrastodon_registry::register_thing!(AzureServicePrincipalPasswordAuditRequest);
cloud_terrastodon_registry::register_operation!(AzureServicePrincipalPasswordAuditRequest);
cloud_terrastodon_registry::register_arbitrary!(AzureServicePrincipalPasswordAuditRequest);
