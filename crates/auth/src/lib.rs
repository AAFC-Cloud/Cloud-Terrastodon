//! Runtime authentication, invocation-owned credential sessions and sensitive token caches.
//! Serializable source and tenant selections are owned by `cloud_terrastodon_auth_types`.

mod azure_cli_local_accounts;
pub use azure_cli_local_accounts::read_azure_cli_local_accounts;
mod account_credential_provisioning;
mod account_sign_in_prompt;
mod auth_bearer_ext;
mod bmc_helix_account_session;
mod bmc_helix_session;
pub use cloud_terrastodon_command::CancellationScope;
mod auth_context;
mod cloud_terrastodon_account_admission;
mod cloud_terrastodon_account_admission_state;
mod cloud_terrastodon_account_authentication;
mod cloud_terrastodon_account_catalogue;
mod cloud_terrastodon_account_default;
mod cloud_terrastodon_account_lease;
mod cloud_terrastodon_account_secret_store;
mod cloud_terrastodon_account_store;
mod gitea_account_login_metadata;
pub use bmc_helix_account_session::BmcHelixAccountSession;
pub use cloud_terrastodon_account_catalogue::CloudTerrastodonAccountCatalogue;
pub use cloud_terrastodon_account_default::CloudTerrastodonAccountDefault;
pub use cloud_terrastodon_account_store::CloudTerrastodonAccountStore;
mod auth_logout_error;
mod azure_access_token;
mod azure_bearer_token;
mod azure_claims;
mod azure_cli_account_identity;
mod azure_cli_account_name;
mod azure_cli_credential_error;
mod azure_cli_session;
mod azure_cli_session_store;
mod azure_cli_sessions;
mod azure_cli_sign_in_mode;
mod azure_cli_sign_in_process;
mod azure_devops_pat;
mod azure_devops_rest_client;
mod browser_access_token;
mod browser_authorization_callback_listener;
mod browser_authorization_callback_response;
mod browser_opener;
mod browser_session;
#[cfg(windows)]
mod browser_session_metadata;
mod browser_token_cache;
mod browser_token_cache_key;
mod browser_token_response;
mod browser_token_session;
mod cloud_terrastodon_credential_identity;
mod credential_authentication_provider;
mod entra_authenticated_user_identity;
mod entra_token_request_error;
mod jwt;
#[cfg(test)]
mod multi_source_authentication_tests;
mod resolved_auth_context;
#[cfg(windows)]
mod windows_credential_manager;
#[cfg(windows)]
mod windows_credential_manager_target_name;
mod workload_identity;
mod workload_identity_config;
mod workload_identity_token_response;

pub use account_sign_in_prompt::AccountSignInPrompt;
pub use auth_bearer_ext::*;
pub use auth_context::*;
pub use azure_access_token::*;
pub use azure_bearer_token::*;
pub use azure_claims::*;
pub use azure_cli_account_name::AzureCliAccountName;
pub use azure_cli_credential_error::AzureCliCredentialError;
pub(crate) use azure_cli_sessions::AzureCliSessions;
pub use azure_devops_pat::*;
pub use azure_devops_rest_client::*;
pub use browser_session::BrowserSession;
pub use browser_token_cache::BrowserTokenCache;
pub use credential_authentication_provider::CredentialAuthenticationProvider;
pub use entra_token_request_error::EntraTokenRequestError;
pub use jwt::*;
pub use resolved_auth_context::ResolvedAuthContext;
#[cfg(windows)]
pub use windows_credential_manager::*;
#[cfg(windows)]
pub use windows_credential_manager_target_name::*;
pub use workload_identity_config::WorkloadIdentityConfig;

mod container_registry_access_token_response;
mod container_registry_authorization;
mod container_registry_refresh_token_response;

mod cloud_terrastodon_account_binding;
mod cloud_terrastodon_account_bindings;

#[cfg(test)]
mod direct_work_retirement_tests;
