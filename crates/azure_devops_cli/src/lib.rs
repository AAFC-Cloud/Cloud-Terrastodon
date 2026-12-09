//! Azure DevOps command parsing, dispatch, and presentation built on the SDK.

pub mod agent;
pub mod agent_package;
mod audit_azure_devops;
pub mod audit_cli;
mod azure_devops_audit_summary;
pub mod azure_devops_command_cli;
mod azure_devops_entra_permissions_cli;
pub mod azure_devops_rest_command_cli;
mod azure_devops_rest_subspace;
pub mod build;
pub mod group;
pub mod license_entitlement;
pub mod organization;
pub mod project;
pub mod repo;
pub mod service_endpoint;
pub mod team;
pub mod test;
pub mod work_item;

pub use audit_azure_devops::audit_azure_devops;
pub use audit_cli::AzureDevOpsAuditArgs;
pub use azure_devops_command_cli::AzureDevOpsArgs;
pub use azure_devops_command_cli::AzureDevOpsCommand;
pub use azure_devops_entra_permissions_cli::AzureDevOpsEntraPermissionsArgs;
pub use azure_devops_rest_subspace::AzureDevOpsRestSubspace;
