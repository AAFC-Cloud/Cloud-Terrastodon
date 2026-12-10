//! Shared account registration, authentication selection, and metadata resolution commands.

mod account_add_browser_cli;
mod account_list_cli;
mod account_login_azure_cli;
mod agent_account_sign_in;
mod azure_argument_canonicalizers;
mod azure_authentication_cli;
mod azure_devops_authentication_cli;
mod notebook_account_sign_in;

pub use account_add_browser_cli::AccountAddBrowserArgs;
pub use account_list_cli::AccountListArgs;
pub use account_login_azure_cli::AccountLoginAzureArgs;
pub use agent_account_sign_in::AgentAccountSignIn;
pub use azure_authentication_cli::AzureAuthenticationArgs;
pub use azure_devops_authentication_cli::AzureDevOpsAuthenticationArgs;
pub use notebook_account_sign_in::NotebookAccountSignIn;
