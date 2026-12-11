use super::audit_cli::AzureDevOpsAuditArgs;
use super::azure_devops_rest_command_cli::AzureDevOpsRestArgs;
use crate::agent::AzureDevOpsAgentArgs;
use crate::azure_devops_entra_permissions_cli::AzureDevOpsEntraPermissionsArgs;
use crate::build::AzureDevOpsBuildArgs;
use crate::group::AzureDevOpsGroupArgs;
use crate::license_entitlement::AzureDevOpsLicenseEntitlementArgs;
use crate::organization::AzureDevOpsOrganizationArgs;
use crate::project::AzureDevOpsProjectArgs;
use crate::repo::AzureDevOpsRepoArgs;
use crate::service_endpoint::AzureDevOpsServiceEndpointArgs;
use crate::team::AzureDevOpsTeamArgs;
use crate::test::AzureDevOpsTestArgs;
use crate::work_item::AzureDevOpsWorkItemArgs;
use cloud_terrastodon_app::CliFamily;
use cloud_terrastodon_app::CliFamilyFuture;
use cloud_terrastodon_app::CliOutput;
use cloud_terrastodon_execution::CloudTerrastodonExecutor;
use eyre::Result;
use facet::Facet;

/// Arguments for Azure DevOps-specific operations.
#[derive(Facet, Debug, Clone)]
pub struct AzureDevOpsArgs {
    #[facet(figue::subcommand)]
    pub command: AzureDevOpsCommand,
}

impl CliFamily for AzureDevOpsArgs {
    fn invoke_family<'a>(&'a self, executor: &'a CloudTerrastodonExecutor) -> CliFamilyFuture<'a> {
        Box::pin(self.clone().invoke(executor))
    }
}

cloud_terrastodon_registry::register_thing!(AzureDevOpsArgs);

cloud_terrastodon_app::register_cli_family!(AzureDevOpsArgs, "azure-dev-ops", &["azdo"]);

impl AzureDevOpsArgs {
    pub async fn invoke(self, executor: &CloudTerrastodonExecutor) -> Result<CliOutput> {
        self.command.invoke(executor).await
    }
}

/// Azure DevOps-specific commands.
#[derive(Facet, Debug, Clone)]
#[repr(u8)]
pub enum AzureDevOpsCommand {
    /// Build runs, pipeline definitions, and definition folders.
    Build(AzureDevOpsBuildArgs),
    /// Audit Azure DevOps resources for configuration issues.
    Audit(AzureDevOpsAuditArgs),
    /// Inspect Azure DevOps permissions for an Entra user, group, or app registration.
    EntraPermissions(AzureDevOpsEntraPermissionsArgs),
    /// Issue raw Azure DevOps REST requests.
    Rest(AzureDevOpsRestArgs),
    /// Tracked organizations and organization-scoped commands (for example org groups).
    #[facet(figue::alias = "org")]
    Organization(AzureDevOpsOrganizationArgs),
    /// Project-level operations (list, show, groups, teams, members, ...).
    Project(AzureDevOpsProjectArgs),
    /// Compatibility alias for `project group` commands.
    Group(AzureDevOpsGroupArgs),
    /// Compatibility alias for `project team` commands.
    Team(AzureDevOpsTeamArgs),
    /// Repository-related operations.
    Repo(AzureDevOpsRepoArgs),
    /// Service endpoint-related operations.
    ServiceEndpoint(AzureDevOpsServiceEndpointArgs),
    /// License entitlement-related operations.
    LicenseEntitlement(AzureDevOpsLicenseEntitlementArgs),
    /// Agent-related operations (e.g. package list).
    Agent(AzureDevOpsAgentArgs),
    /// Work items, queries, fields, and relations.
    WorkItem(AzureDevOpsWorkItemArgs),
    /// Test-related commands (e.g. test plan subcommands).
    Test(AzureDevOpsTestArgs),
}

impl AzureDevOpsCommand {
    pub async fn invoke(self, executor: &CloudTerrastodonExecutor) -> Result<CliOutput> {
        // Box child futures so large commands do not enlarge every dispatcher stack frame.
        match self {
            AzureDevOpsCommand::Build(args) => Box::pin(args.invoke(executor)).await,
            AzureDevOpsCommand::Project(args) => Box::pin(args.invoke(executor)).await,
            AzureDevOpsCommand::Audit(args) => Box::pin(args.invoke(executor)).await,
            AzureDevOpsCommand::EntraPermissions(args) => Box::pin(args.invoke(executor)).await,
            AzureDevOpsCommand::Rest(args) => Box::pin(args.invoke(executor)).await,
            AzureDevOpsCommand::Organization(args) => Box::pin(args.invoke(executor)).await,
            AzureDevOpsCommand::Group(args) => Box::pin(args.invoke(executor)).await,
            AzureDevOpsCommand::Team(args) => Box::pin(args.invoke(executor)).await,
            AzureDevOpsCommand::Repo(args) => Box::pin(args.invoke(executor)).await,
            AzureDevOpsCommand::ServiceEndpoint(args) => Box::pin(args.invoke(executor)).await,
            AzureDevOpsCommand::LicenseEntitlement(args) => Box::pin(args.invoke(executor)).await,
            AzureDevOpsCommand::Agent(args) => Box::pin(args.invoke(executor)).await,
            AzureDevOpsCommand::WorkItem(args) => Box::pin(args.invoke(executor)).await,
            AzureDevOpsCommand::Test(args) => Box::pin(args.invoke(executor)).await,
        }
    }
}
