use cloud_terrastodon_app::CliOutput;
use cloud_terrastodon_auth_cli::AzureAuthenticationArgs;
use cloud_terrastodon_azure::EntraGroupId;
use cloud_terrastodon_azure::EntraGroupMemberRemoveRequest;
use cloud_terrastodon_azure::EntraGroupMembersListRequest;
use cloud_terrastodon_azure::EntraUserArgument;
use cloud_terrastodon_azure::EntraUserGetRequest;
use cloud_terrastodon_azure_devops::AzureDevOpsAccountLicenseType;
use cloud_terrastodon_azure_devops::AzureDevOpsGroupLicenseEntitlementsRequest;
use cloud_terrastodon_azure_devops::AzureDevOpsLicenseRuleAssignmentSource;
use cloud_terrastodon_azure_devops::AzureDevOpsLicenseType;
use cloud_terrastodon_azure_devops::AzureDevOpsMsdnLicenseType;
use cloud_terrastodon_azure_devops::AzureDevOpsOrganizationUrl;
use cloud_terrastodon_azure_devops::AzureDevOpsUserArgument;
use cloud_terrastodon_azure_devops::AzureDevOpsUserLicenseEntitlementListRequest;
use cloud_terrastodon_azure_devops::AzureDevOpsUserLicenseEntitlementUpdateRequest;
use cloud_terrastodon_execution::CloudTerrastodonExecutor;
use cloud_terrastodon_execution::ExecutableRequest;
use cloud_terrastodon_execution::ExecutionFuture;
use cloud_terrastodon_execution::Operation;
use cloud_terrastodon_execution::Peek;
use cloud_terrastodon_execution::ResolvedAuthenticationScope;
use cloud_terrastodon_execution::action_subspace_ref;
use cloud_terrastodon_registry::ActionSubspaceSpec;
use cloud_terrastodon_registry::SingleActionSubspace;
use eyre::Context;
use eyre::ContextCompat;
use eyre::Result;
use eyre::ensure;
use facet::Facet;
use facet::Shape;
use std::borrow::Cow;
use tracing::debug;
use tracing::info;

/// Demote a user to Stakeholder license level, including removing the user from any groups involved in transitive license assignment.
#[derive(Facet, Debug, Clone)]
pub struct AzureDevOpsLicenseEntitlementUserRevokeArgs {
    /// Azure DevOps organization name or URL.
    #[facet(figue::named, figue::alias = "org")]
    pub organization: AzureDevOpsOrganizationUrl,
    /// User email/UPN or Azure DevOps user ID.
    #[facet(figue::named, proxy = String)]
    pub user: AzureDevOpsUserArgument<'static>,

    #[facet(flatten)]
    pub authentication: AzureAuthenticationArgs,
}

impl Operation for AzureDevOpsLicenseEntitlementUserRevokeArgs {
    type Subspace = SingleActionSubspace;
    type Output = ();
    type Error = eyre::Report;

    const OPERATION_SHAPE: &'static Shape = Self::SHAPE;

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
            [
                action_subspace_ref::<AzureDevOpsUserLicenseEntitlementListRequest<'static>>(
                    SingleActionSubspace::Default,
                ),
                action_subspace_ref::<EntraUserGetRequest<'static>>(SingleActionSubspace::Default),
                action_subspace_ref::<AzureDevOpsGroupLicenseEntitlementsRequest<'static>>(
                    SingleActionSubspace::Default,
                ),
                action_subspace_ref::<EntraGroupMembersListRequest>(SingleActionSubspace::Default),
                action_subspace_ref::<EntraGroupMemberRemoveRequest>(SingleActionSubspace::Default),
                action_subspace_ref::<AzureDevOpsUserLicenseEntitlementUpdateRequest<'static>>(
                    SingleActionSubspace::Default,
                ),
            ],
        )
    }

    fn invoke<'a>(self, executor: CloudTerrastodonExecutor) -> ExecutionFuture<'a, Self::Output>
    where
        Self: 'a,
    {
        Box::pin(async move {
            let authentication = self.authentication.resolve(&executor).await?;

            let entitlements = AzureDevOpsUserLicenseEntitlementListRequest {
                org_url: Cow::Borrowed(&self.organization),
                auth_selection: authentication.into(),
            }
            .execute(&executor)
            .await?;

            let user_entitlement = {
                let user_predicate = self.user.as_predicate()?;
                let mut matches = entitlements.into_iter().filter(|e| user_predicate(e));
                let user_entitlement = matches
                    .next()
                    .wrap_err_with(|| format!("No license entitlement found matching {self:?}"))?;
                ensure!(
                    matches.next().is_none(),
                    "Multiple license entitlements match {}",
                    self.user,
                );
                user_entitlement
            };

            debug!(?user_entitlement, "Found entitlement");
            let license = user_entitlement.license();

            if matches!(
                &license,
                AzureDevOpsLicenseType::Account(
                    AzureDevOpsAccountLicenseType::Stakeholder
                        | AzureDevOpsAccountLicenseType::None,
                ) | AzureDevOpsLicenseType::Msdn(AzureDevOpsMsdnLicenseType::None)
            ) {
                info!(
                    user_devops_id = %user_entitlement.id,
                    user_display_name = %user_entitlement.user.display_name,
                    user_devops_license = ?license,
                    "User does not have a premium license, skipping revocation"
                );
                return Ok(());
            }

            let assignment_source = &user_entitlement.access_level.assignment_source;
            if *assignment_source == AzureDevOpsLicenseRuleAssignmentSource::GroupRule {
                // Membership listings can expose only object IDs. Resolve the selected
                // user once, rather than interpreting an unavailable UPN as absence.
                let entra_user_id = EntraUserGetRequest {
                    lookup: EntraUserArgument::try_from(
                        user_entitlement.user.principal_name.as_str(),
                    )?,
                    authentication,
                }
                .execute(&executor)
                .with_invalidation(true)
                .await
                .wrap_err("Resolving the Entra user before removing license-granting memberships")?
                .id;
                // Find the rule that is granting the license and remove the user from that group

                // Fetch groups that are granting licenses
                let group_entitlements = AzureDevOpsGroupLicenseEntitlementsRequest {
                    org_url: Cow::Borrowed(&self.organization),
                    auth_selection: authentication.into(),
                }
                .execute(&executor)
                .await?;

                // Identify groups which grant the license that the user has
                for group_license_entitlement in group_entitlements.iter() {
                    let matches = group_license_entitlement
                        .license_rule
                        .matches_license(&license);
                    debug!(
                        group_display_name = %group_license_entitlement.group.display_name,
                        group_origin_id = %group_license_entitlement.group.origin_id,
                        group_licensing_source = ?group_license_entitlement.license_rule.licensing_source,
                        group_account_license_type = ?group_license_entitlement.license_rule.account_license_type,
                        group_msdn_license_type = ?group_license_entitlement.license_rule.msdn_license_type,
                        matches,
                        "Checking group entitlement against user license"
                    );
                    if !matches {
                        continue;
                    }

                    let group_entra_id = group_license_entitlement
                        .group
                        .origin_id
                        .parse::<EntraGroupId>()?;
                    let group_entra_members = EntraGroupMembersListRequest {
                        group_id: group_entra_id,
                        authentication,
                    }
                    .execute(&executor)
                    .with_invalidation(true)
                    .await?;
                    let user_in_group = group_entra_members
                        .iter()
                        .any(|principal| principal.id() == entra_user_id);
                    debug!(
                        group_display_name = %group_license_entitlement.group.display_name,
                        group_origin_id = %group_license_entitlement.group.origin_id,
                        group_member_count = group_entra_members.len(),
                        user_in_group,
                        "Checked if user is in group granting license"
                    );

                    if user_in_group {
                        info!(
                            user_devops_id = %user_entitlement.id,
                            user_display_name = %user_entitlement.user.display_name,
                            user_devops_license = ?license,
                            group_display_name = %group_license_entitlement.group.display_name,
                            group_origin_id = %group_license_entitlement.group.origin_id,
                            "User is granted license via this group - removing the user from this group to revoke the license"
                        );

                        executor
                            .deferred(
                                "finishing group-member removal and invalidating its inventory",
                                async |protected| {
                                    EntraGroupMemberRemoveRequest {
                                        authentication,
                                        group_id: group_entra_id,
                                        member_id: entra_user_id.into(),
                                    }
                                    .execute(&protected)
                                    .await?;
                                    EntraGroupMembersListRequest {
                                        group_id: group_entra_id,
                                        authentication,
                                    }
                                    .execute(&protected)
                                    .invalidate()
                                    .await
                                },
                            )
                            .await?;
                    }
                }
            } else {
                // The documented add-user example reports `unknown` for a direct assignment.
                // Keep the change confined to the selected user's own license.
                ensure!(
                    *assignment_source == AzureDevOpsLicenseRuleAssignmentSource::Unknown,
                    "Cannot revoke a license with assignment source {assignment_source:?}",
                );
                AzureDevOpsUserLicenseEntitlementUpdateRequest {
                    org_url: Cow::Borrowed(&self.organization),
                    auth_selection: authentication.into(),
                    user: user_entitlement.id.into(),
                    license_kind: AzureDevOpsLicenseType::Account(
                        AzureDevOpsAccountLicenseType::Stakeholder,
                    ),
                }
                .execute(&executor)
                .await?;
            }

            Ok(())
        })
    }
}

impl AzureDevOpsLicenseEntitlementUserRevokeArgs {
    pub async fn invoke(self, executor: &CloudTerrastodonExecutor) -> Result<CliOutput> {
        self.execute(executor).await?;
        Ok(CliOutput::none())
    }
}

async fn prepare_license_entitlement_user_revoke(
    args: &mut AzureDevOpsLicenseEntitlementUserRevokeArgs,
    executor: &CloudTerrastodonExecutor,
) -> Result<Option<ResolvedAuthenticationScope>> {
    args.authentication
        .pin_authentication_scope(executor)
        .await
        .wrap_err("resolving the standalone shell's Azure identity")
        .map(Some)
}

cloud_terrastodon_registry::register_thing!(AzureDevOpsLicenseEntitlementUserRevokeArgs);

cloud_terrastodon_registry::register_operation!(AzureDevOpsLicenseEntitlementUserRevokeArgs, cli);

cloud_terrastodon_app::register_cli_prepare!(
    AzureDevOpsLicenseEntitlementUserRevokeArgs,
    prepare_license_entitlement_user_revoke
);
