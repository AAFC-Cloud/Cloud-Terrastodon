use crate::audit_azure_devops;
use crate::azure_devops_audit_summary::AzureDevOpsAuditSummary;
use cloud_terrastodon_app::CliOutput;
use cloud_terrastodon_auth_cli::AzureAuthenticationArgs;
use cloud_terrastodon_azure::EntraUserListRequest;
use cloud_terrastodon_azure_devops::AzureDevOpsGroupsForMemberRequest;
use cloud_terrastodon_azure_devops::AzureDevOpsGroupsListRequest;
use cloud_terrastodon_azure_devops::AzureDevOpsGroupsListSubspace;
use cloud_terrastodon_azure_devops::AzureDevOpsOrganizationUrl;
use cloud_terrastodon_azure_devops::AzureDevOpsProjectsListRequest;
use cloud_terrastodon_azure_devops::AzureDevOpsTestPlanListRequest;
use cloud_terrastodon_azure_devops::AzureDevOpsTestSuiteListRequest;
use cloud_terrastodon_azure_devops::AzureDevOpsUserLicenseEntitlementListRequest;
use cloud_terrastodon_cli_types::HumantimeDurationCli;
use cloud_terrastodon_execution::CloudTerrastodonExecutor;
use cloud_terrastodon_execution::ExecutableRequest;
use cloud_terrastodon_execution::ExecutionFuture;
use cloud_terrastodon_execution::Operation;
use cloud_terrastodon_execution::Peek;
use cloud_terrastodon_execution::ResolvedAuthenticationScope;
use cloud_terrastodon_execution::action_subspace_ref;
use cloud_terrastodon_registry::ActionSubspaceSpec;
use cloud_terrastodon_registry::SingleActionSubspace;
use eyre::ContextCompat;
use eyre::Result;
use eyre::WrapErr;
use facet::Facet;
use facet::Shape;
use std::time::Duration;

/// Default inactivity threshold for paid licenses, using two humantime months.
pub const DEFAULT_PAID_LICENSE_INACTIVITY_THRESHOLD: Duration = Duration::from_secs(2 * 2_630_016);
/// Default inactivity threshold for Test Plans licenses, using 60 days.
pub const DEFAULT_TEST_LICENSE_INACTIVITY_THRESHOLD: Duration =
    Duration::from_secs(60 * 24 * 60 * 60);

/// Arguments for auditing Azure DevOps resources.
#[derive(Facet, Debug, Clone)]
pub struct AzureDevOpsAuditArgs {
    /// Azure DevOps organization name or URL.
    #[facet(figue::named, figue::alias = "org")]
    pub organization: AzureDevOpsOrganizationUrl,

    #[facet(flatten)]
    pub authentication: AzureAuthenticationArgs,

    /// Refresh every inventory used by the audit, including project and member reads.
    #[facet(figue::named, default)]
    pub clean: bool,

    /// The amount of time until an Azure DevOps paid license is considered unused.
    /// Defaults to two humantime months (30.44 days each).
    #[facet(figue::named, default = HumantimeDurationCli(DEFAULT_PAID_LICENSE_INACTIVITY_THRESHOLD.into()))]
    pub paid_license_inactivity_threshold: HumantimeDurationCli,
    /// The amount of time until an Azure DevOps "Test Plan" license is considered unused.
    /// This is more aggressive than the paid license threshold because test plan licenses are expensive.
    #[facet(figue::named, default = HumantimeDurationCli(DEFAULT_TEST_LICENSE_INACTIVITY_THRESHOLD.into()))]
    pub test_license_inactivity_threshold: HumantimeDurationCli,
}

impl Operation for AzureDevOpsAuditArgs {
    type Subspace = SingleActionSubspace;
    type Output = AzureDevOpsAuditSummary;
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
                action_subspace_ref::<EntraUserListRequest>(SingleActionSubspace::Default),
                action_subspace_ref::<AzureDevOpsProjectsListRequest<'static>>(
                    SingleActionSubspace::Default,
                ),
                action_subspace_ref::<AzureDevOpsTestPlanListRequest<'static>>(
                    SingleActionSubspace::Default,
                ),
                action_subspace_ref::<AzureDevOpsTestSuiteListRequest<'static>>(
                    SingleActionSubspace::Default,
                ),
                action_subspace_ref::<AzureDevOpsGroupsForMemberRequest<'static>>(
                    SingleActionSubspace::Default,
                ),
                action_subspace_ref::<AzureDevOpsGroupsListRequest<'static>>(
                    AzureDevOpsGroupsListSubspace::ById,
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
            let output = audit_azure_devops(
                self.organization,
                self.test_license_inactivity_threshold.0.into(),
                self.paid_license_inactivity_threshold.0.into(),
                authentication,
                self.clean,
                &executor,
            )
            .await?;
            let summary = output
                .peek_facet()
                .wrap_err("Azure DevOps audit did not return a structured summary")?
                .get::<AzureDevOpsAuditSummary>()
                .map_err(|error| {
                    eyre::eyre!("Azure DevOps audit returned an unexpected summary: {error}")
                })?;
            Ok(AzureDevOpsAuditSummary {
                total_problems: summary.total_problems,
                total_cost_waste_cad: summary.total_cost_waste_cad,
                message_counts: summary.message_counts.clone(),
            })
        })
    }
}

impl AzureDevOpsAuditArgs {
    /// Select the organization and Azure account, using the normal inactivity thresholds.
    pub fn new(org: AzureDevOpsOrganizationUrl, authentication: AzureAuthenticationArgs) -> Self {
        Self {
            organization: org,
            authentication,
            clean: false,
            paid_license_inactivity_threshold: HumantimeDurationCli(
                DEFAULT_PAID_LICENSE_INACTIVITY_THRESHOLD.into(),
            ),
            test_license_inactivity_threshold: HumantimeDurationCli(
                DEFAULT_TEST_LICENSE_INACTIVITY_THRESHOLD.into(),
            ),
        }
    }

    pub async fn invoke(self, executor: &CloudTerrastodonExecutor) -> Result<CliOutput> {
        Ok(CliOutput::facet(self.execute(executor).await?))
    }
}

async fn prepare_azure_devops_audit(
    args: &mut AzureDevOpsAuditArgs,
    executor: &CloudTerrastodonExecutor,
) -> Result<Option<ResolvedAuthenticationScope>> {
    args.authentication
        .pin_authentication_scope(executor)
        .await
        .wrap_err("resolving the standalone shell's Azure identity")
        .map(Some)
}

cloud_terrastodon_registry::register_thing!(AzureDevOpsAuditArgs);

cloud_terrastodon_registry::register_operation!(AzureDevOpsAuditArgs, cli);

cloud_terrastodon_app::register_cli_prepare!(AzureDevOpsAuditArgs, prepare_azure_devops_audit);
