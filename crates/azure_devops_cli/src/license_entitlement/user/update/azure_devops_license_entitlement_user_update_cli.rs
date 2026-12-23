use super::azure_devops_license_update_outcome::AzureDevOpsLicenseUpdateOutcome;
use super::azure_devops_license_update_report::AzureDevOpsLicenseUpdateReport;
use cloud_terrastodon_app::CliOutput;
use cloud_terrastodon_auth_cli::AzureDevOpsAuthenticationArgs;
use cloud_terrastodon_azure_devops::AzureDevOpsAccountLicenseType;
use cloud_terrastodon_azure_devops::AzureDevOpsLicenseAccessLevelUpdate;
use cloud_terrastodon_azure_devops::AzureDevOpsLicenseType;
use cloud_terrastodon_azure_devops::AzureDevOpsOrganizationUrl;
use cloud_terrastodon_azure_devops::AzureDevOpsUserArgument;
use cloud_terrastodon_azure_devops::AzureDevOpsUserLicenseEntitlementNotFound;
use cloud_terrastodon_azure_devops::AzureDevOpsUserLicenseEntitlementShowRequest;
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
use eyre::Result;
use eyre::WrapErr;
use facet::Facet;
use facet::Shape;
use std::borrow::Cow;
use tracing::error;
use tracing::info;

#[derive(Facet, Debug, Clone)]
/// Update an Azure DevOps user's license entitlement.
pub struct AzureDevOpsLicenseEntitlementUserUpdateArgs {
    #[facet(flatten)]
    pub authentication: AzureDevOpsAuthenticationArgs,

    /// Azure DevOps organization name or URL.
    #[facet(figue::named, figue::alias = "org")]
    pub organization: AzureDevOpsOrganizationUrl,
    /// User email/UPN or Azure DevOps user ID.
    #[facet(figue::named)]
    pub user: Vec<AzureDevOpsUserArgument<'static>>,

    /// Bail if the user has a license that does not equal this field.
    /// Bail if the user has no license when this field is not Stakeholder.
    #[facet(figue::named)]
    pub has_license: Option<AzureDevOpsLicenseType>,

    /// Desired license kind (e.g. "Account-Express", "Account-Advanced")
    #[facet(figue::named)]
    pub license: AzureDevOpsLicenseType,
}

impl Operation for AzureDevOpsLicenseEntitlementUserUpdateArgs {
    type Subspace = SingleActionSubspace;
    type Output = AzureDevOpsLicenseUpdateReport;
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
                action_subspace_ref::<AzureDevOpsUserLicenseEntitlementShowRequest<'static>>(
                    SingleActionSubspace::Default,
                ),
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
            AzureDevOpsLicenseAccessLevelUpdate::try_from(&self.license)?;
            let auth_selection = self
                .authentication
                .resolve(&self.organization, &executor)
                .await?;

            let mut outcomes = Vec::new();
            for user in self.user {
                let was = if let Some(expected) = &self.has_license {
                    let lookup = AzureDevOpsUserLicenseEntitlementShowRequest {
                        org_url: Cow::Borrowed(&self.organization),
                        user: (&user).into(),
                        auth_selection,
                    }
                    .execute(&executor)
                    .with_invalidation(true)
                    .await;
                    executor.cancellation().bail_if_cancelled()?;
                    match lookup {
                        Ok(entitlement) => {
                            let license = entitlement.license();
                            if license == self.license {
                                info!(
                                    %user,
                                    %license,
                                    "User already has desired license, no change needed"
                                );
                                outcomes
                                    .push(AzureDevOpsLicenseUpdateOutcome::NoChangeNeeded(user));
                                continue;
                            }
                            if &license != expected {
                                error!(
                                    %user,
                                    existing = %license,
                                    %expected,
                                    "User has license that does not match expected, skipping update"
                                );
                                outcomes.push(
                                    AzureDevOpsLicenseUpdateOutcome::SkippedDueToLicenseMatchFailure {
                                        user,
                                        was: entitlement,
                                    },
                                );
                                continue;
                            }
                            Some(entitlement)
                        }
                        Err(error)
                            if error
                                .downcast_ref::<AzureDevOpsUserLicenseEntitlementNotFound>()
                                .is_some() =>
                        {
                            if expected
                                != &AzureDevOpsLicenseType::Account(
                                    AzureDevOpsAccountLicenseType::Stakeholder,
                                )
                            {
                                error!(
                                    %user,
                                    %expected,
                                    "User has no license entitlement, skipping update"
                                );
                                outcomes.push(AzureDevOpsLicenseUpdateOutcome::SkippedDueToLicenseMatchFailureDueToMissingLicense(
                                    user,
                                ));
                                continue;
                            }
                            None
                        }
                        Err(error) => {
                            error!(
                                %user,
                                %expected,
                                "Couldn't verify the expected license, skipping update: {error:#}"
                            );
                            outcomes.push(
                                AzureDevOpsLicenseUpdateOutcome::SkippedDueToLookupFailure {
                                    user,
                                    error: format!("{error:#}"),
                                },
                            );
                            continue;
                        }
                    }
                } else {
                    None
                };

                info!(
                    ?user,
                    ?self.has_license,
                    %self.license,
                    "Updating license entitlement for user"
                );

                AzureDevOpsUserLicenseEntitlementUpdateRequest {
                    org_url: Cow::Borrowed(&self.organization),
                    auth_selection,
                    user: (&user).into(),
                    license_kind: self.license.clone(),
                }
                .execute(&executor)
                .await?;
                outcomes.push(AzureDevOpsLicenseUpdateOutcome::Updated { user, was });
            }

            // Wait for it to take effect
            let wait = match outcomes
                .iter()
                .any(|o| matches!(o, AzureDevOpsLicenseUpdateOutcome::Updated { .. }))
            {
                true => std::time::Duration::from_mins(1),
                false => std::time::Duration::from_mins(0),
            };
            info!(
                ?wait,
                "Waiting for license entitlement updates to take effect..."
            );
            tokio::time::sleep(wait).await;

            let mut verified_outcomes = Vec::with_capacity(outcomes.len());
            let mut invalidated = false;
            for outcome in outcomes {
                let AzureDevOpsLicenseUpdateOutcome::Updated { user, was } = outcome else {
                    verified_outcomes.push(outcome);
                    continue;
                };
                let new_license = AzureDevOpsUserLicenseEntitlementShowRequest {
                    org_url: Cow::Borrowed(&self.organization),
                    user: (&user).into(),
                    auth_selection,
                }
                .execute(&executor)
                // Refresh the shared inventory once, at the first actual verification.
                .with_invalidation(!invalidated)
                .await?;
                invalidated = true;
                let actual_license = new_license.license();
                if actual_license != self.license {
                    error!(
                        %user,
                        ?was,
                        expected = %self.license,
                        actual = %actual_license,
                        "License entitlement update did not take effect after waiting"
                    );
                    verified_outcomes.push(
                        AzureDevOpsLicenseUpdateOutcome::UpdateDidntTakeEffect {
                            user,
                            was,
                            now: new_license,
                        },
                    );
                } else {
                    verified_outcomes.push(AzureDevOpsLicenseUpdateOutcome::Updated { user, was });
                }
            }
            Ok(AzureDevOpsLicenseUpdateReport {
                desired_license: self.license,
                outcomes: verified_outcomes,
            })
        })
    }
}

impl AzureDevOpsLicenseEntitlementUserUpdateArgs {
    pub async fn invoke(self, executor: &CloudTerrastodonExecutor) -> Result<CliOutput> {
        Ok(CliOutput::facet_with_text(
            self.execute(executor).await?,
            AzureDevOpsLicenseUpdateReport::write_text,
        ))
    }
}

async fn prepare_license_entitlement_user_update(
    args: &mut AzureDevOpsLicenseEntitlementUserUpdateArgs,
    executor: &CloudTerrastodonExecutor,
) -> Result<Option<ResolvedAuthenticationScope>> {
    args.authentication
        .pin_authentication_scope(&args.organization, executor)
        .await
        .wrap_err("resolving the standalone shell's Azure DevOps identity")
        .map(Some)
}

cloud_terrastodon_registry::register_thing!(AzureDevOpsLicenseEntitlementUserUpdateArgs);

cloud_terrastodon_registry::register_operation!(AzureDevOpsLicenseEntitlementUserUpdateArgs, cli);

cloud_terrastodon_app::register_cli_prepare!(
    AzureDevOpsLicenseEntitlementUserUpdateArgs,
    prepare_license_entitlement_user_update
);

cloud_terrastodon_app::register_cli_text_formatter!(
    AzureDevOpsLicenseEntitlementUserUpdateArgs,
    AzureDevOpsLicenseUpdateReport,
    AzureDevOpsLicenseUpdateReport::write_text,
);
