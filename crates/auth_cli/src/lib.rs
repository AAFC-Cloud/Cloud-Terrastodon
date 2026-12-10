//! Shared account registration, authentication selection, and metadata resolution commands.

mod account_add_browser_cli;
mod account_list_cli;
mod account_login_azure_cli;
mod agent_account_sign_in;
mod azure_argument_canonicalizers;
mod azure_authentication_cli;
mod azure_devops_authentication_cli;
mod local_identity_filter;
mod notebook_account_sign_in;

pub use account_add_browser_cli::AccountAddBrowserArgs;
pub use account_list_cli::AccountListArgs;
pub use account_login_azure_cli::AccountLoginAzureArgs;
pub use agent_account_sign_in::AgentAccountSignIn;
pub use azure_authentication_cli::AzureAuthenticationArgs;
pub use azure_devops_authentication_cli::AzureDevOpsAuthenticationArgs;
pub use local_identity_filter::load_visible_account_catalogue;
pub use local_identity_filter::profile_matches_account_filter;
pub use local_identity_filter::resolve_account_in_catalogue;
pub use local_identity_filter::resolve_local_account_filter;
pub use local_identity_filter::resolve_local_tenant_filter;
pub use notebook_account_sign_in::NotebookAccountSignIn;
