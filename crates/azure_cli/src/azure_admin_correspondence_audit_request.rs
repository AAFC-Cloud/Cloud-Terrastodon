use crate::AzureAuditFinding;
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
use std::collections::HashSet;

/// Check admin-prefixed users for a corresponding inventory UPN in other_mails.
#[derive(Debug, Arbitrary, Facet)]
pub struct AzureAdminCorrespondenceAuditRequest {
    pub authentication: AzureBearerAuthenticationSelection,
}

impl CacheInvalidationKeys for AzureAdminCorrespondenceAuditRequest {
    fn cache_keys_to_invalidate(&self) -> eyre::Result<Vec<CacheKey>> {
        EntraPrincipalListRequest {
            authentication: self.authentication,
        }
        .cache_keys_to_invalidate()
    }
}

impl AzureAdminCorrespondenceAuditRequest {
    pub fn evaluate(
        principals: &EntraPrincipalCollection,
        cancellation: &CancellationScope,
    ) -> eyre::Result<Vec<AzureAuditFinding>> {
        let users = principals
            .values()
            .filter_map(|principal| principal.as_user());
        let names = users
            .clone()
            .map(|user| user.user_principal_name.to_lowercase())
            .collect::<HashSet<_>>();
        let mut findings = Vec::new();
        for user in users.filter(|user| {
            user.user_principal_name
                .to_lowercase()
                .starts_with("admin.")
        }) {
            cancellation.bail_if_cancelled()?;
            // Preserve the existing correspondence policy: any inventoried UPN
            // is a match; this extraction does not add an admin-status filter.
            if !user
                .other_mails
                .iter()
                .any(|mail| names.contains(&mail.to_lowercase()))
            {
                findings.push(AzureAuditFinding::AdminWithoutCorrespondingAccount {
                    principal_id: user.id,
                    principal_name: user.display_name.clone(),
                    principal_other_mails: user.other_mails.clone(),
                });
            }
        }
        Ok(findings)
    }
}

impl Operation for AzureAdminCorrespondenceAuditRequest {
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
            Self::evaluate(&principals, executor.cancellation())
        })
    }
}

cloud_terrastodon_registry::register_thing!(AzureAdminCorrespondenceAuditRequest);
cloud_terrastodon_registry::register_operation!(AzureAdminCorrespondenceAuditRequest);
cloud_terrastodon_registry::register_arbitrary!(AzureAdminCorrespondenceAuditRequest);
