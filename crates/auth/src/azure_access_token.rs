use crate::AuthContext;
use crate::AzureBearerToken;
use crate::AzureCliCredentialError;
use crate::CancellationScope;
use crate::browser_access_token::fetch_browser_access_token;
use crate::workload_identity::exchange_workload_identity_assertion;
use cloud_terrastodon_auth_types::AuthSource;
use cloud_terrastodon_auth_types::AuthenticationSelection;
use cloud_terrastodon_auth_types::AzureBearerAuthSource;
use cloud_terrastodon_auth_types::AzureBearerAuthenticationSelection;
use cloud_terrastodon_auth_types::AzureCredentialResource;
use cloud_terrastodon_azure_types::AzureAccessToken;
use cloud_terrastodon_azure_types::AzureTenantId;
use eyre::WrapErr;
use jiff::SignedDuration;
use jiff::Timestamp;
use reqwest::Client;
use std::io::IsTerminal;

const TOKEN_REFRESH_BUFFER_SECONDS: i64 = 120;

/// Acquire a token through this invocation's isolated, explicitly tenant-bound CLI session.
pub async fn fetch_azure_access_token(
    auth_context: &AuthContext,
    tenant: AzureTenantId,
    resource: AzureCredentialResource,
    cancellation: &CancellationScope,
) -> eyre::Result<AzureAccessToken<AzureBearerToken>> {
    let selection = AzureBearerAuthenticationSelection {
        account_id: auth_context.account_id()?,
        auth_source: AzureBearerAuthSource::AzureCli,
        tenant_id: tenant,
    };
    auth_context.admit(&selection.into())?;
    auth_context
        .azure_cli_sessions()
        .ok_or_else(|| eyre::eyre!("Azure CLI session is not configured"))?
        .fetch_bearer_access_token(tenant, resource, cancellation)
        .await
        .map_err(|mut error| {
            if let Some(failure) = error.downcast_mut::<AzureCliCredentialError>()
                && failure.requires_reauthentication()
            {
                failure.selection = Some(selection);
            }
            error
        })
}

/// Acquire a bearer token for an explicit source and tenant, preserving the
/// invocation's admitted credential identity across audiences and refreshes.
pub async fn fetch_azure_bearer_access_token(
    auth_context: &AuthContext,
    tenant: AzureTenantId,
    resource: AzureCredentialResource,
    cancellation: &CancellationScope,
) -> eyre::Result<AzureAccessToken<AzureBearerToken>> {
    let source = match auth_context.source() {
        None => {
            eyre::bail!("the placeholder authentication context cannot acquire access tokens");
        }
        Some(AuthSource::None) => {
            eyre::bail!("authentication is disabled by auth source none");
        }
        Some(source) => AzureBearerAuthSource::try_from(source)?,
    };
    auth_context.admit(&AuthenticationSelection::AzureBearer(
        AzureBearerAuthenticationSelection {
            account_id: auth_context.account_id()?,
            auth_source: source,
            tenant_id: tenant,
        },
    ))?;
    cancellation
        .cancellable_scope(|cancellation| async move {
            match source {
                AzureBearerAuthSource::WorkloadIdentity => {
                    let config = auth_context.workload_identity().ok_or_else(|| {
                        eyre::eyre!("workload identity credentials are not configured")
                    })?;
                    let mut cache = auth_context
                        .workload_identity_token_cache()
                        .ok_or_else(|| {
                            eyre::eyre!("workload identity token cache is not configured")
                        })?
                        .lock()
                        .await;
                    if let Some(token) = cache.get(&(tenant, resource))
                        && is_token_fresh(token, Timestamp::now())
                    {
                        return Ok(token.clone());
                    }
                    let (token, expires_in) = exchange_workload_identity_assertion(
                        &Client::new(),
                        config.token_endpoint()?,
                        config,
                        resource,
                        &cancellation,
                    )
                    .await?;
                    let lifetime = i64::try_from(expires_in)
                        .wrap_err("workload identity token lifetime is out of range")?;
                    let expires_on = Timestamp::now()
                        .checked_add(SignedDuration::from_secs(lifetime))
                        .wrap_err("workload identity token expiry is out of range")?;
                    let token = AzureAccessToken {
                        access_token: AzureBearerToken::new(token),
                        expires_on,
                        subscription: None,
                        tenant,
                        token_type: cloud_terrastodon_azure_types::TokenType::Bearer,
                    };
                    cache.insert((tenant, resource), token.clone());
                    Ok(token)
                }
                AzureBearerAuthSource::AzureCli => {
                    fetch_azure_access_token(auth_context, tenant, resource, &cancellation).await
                }
                AzureBearerAuthSource::Browser => {
                    let client_id = auth_context
                        .browser_session()
                        .ok_or_else(|| {
                            eyre::eyre!(
                                "no named-account browser session was supplied; use `ct account login azure <account> --source browser`"
                            )
                        })?
                        .client_id;
                    fetch_browser_access_token(
                        auth_context
                            .browser_token_cache()
                            .ok_or_else(|| eyre::eyre!("browser token cache is not configured"))?,
                        tenant,
                        client_id,
                        resource,
                        false,
                        &cancellation,
                    )
                    .await
                }
            }
        })
        .await
}

pub(crate) fn is_token_fresh(token: &AzureAccessToken<AzureBearerToken>, now: Timestamp) -> bool {
    token.expires_on.duration_since(now) > SignedDuration::from_secs(TOKEN_REFRESH_BUFFER_SECONDS)
}

pub fn is_headless_auth_context() -> bool {
    std::env::var_os("CI").is_some()
        || std::env::var_os("TF_BUILD").is_some()
        || std::env::var_os("BUILD_BUILDID").is_some()
        || !std::io::stdin().is_terminal()
}

/// Acquire Azure DevOps bearer authorization with an explicit tenant and source.
/// This operation does not acquire a personal access token.
pub async fn fetch_azure_devops_bearer_access_token(
    auth_context: &AuthContext,
    tenant: AzureTenantId,
    cancellation: &CancellationScope,
) -> eyre::Result<AzureAccessToken<AzureBearerToken>> {
    fetch_azure_bearer_access_token(
        auth_context,
        tenant,
        AzureCredentialResource::AzureDevOps,
        cancellation,
    )
    .await
}

#[cfg(test)]
#[allow(
    clippy::disallowed_types,
    reason = "These tests inspect raw JSON returned by the authentication transport."
)]
mod test {
    use crate::AuthContext;
    use crate::AzureBearerToken;
    use crate::azure_access_token::TOKEN_REFRESH_BUFFER_SECONDS;
    use cloud_terrastodon_auth_types::AuthSource;
    use cloud_terrastodon_auth_types::AzureBearerAuthenticationSelection;
    use cloud_terrastodon_azure_types::AzureAccessToken;
    use cloud_terrastodon_azure_types::AzureTenantId;
    use cloud_terrastodon_azure_types::TokenType;
    use cloud_terrastodon_command::CancellationToken;
    use jiff::SignedDuration;
    use jiff::Timestamp;

    #[test]
    fn explicit_context_is_used_for_dispatch() -> eyre::Result<()> {
        let context = AuthContext::explicit(AuthSource::WorkloadIdentity);
        assert_eq!(context.source(), Some(AuthSource::WorkloadIdentity));
        Ok(())
    }

    #[tokio::test]
    async fn headless_cli_auth_fails_before_spawning_azure_cli() {
        CancellationToken::new()
            .cancellable_scope(|cancellation| async move {
                let context = AuthContext::explicit_headless(AuthSource::AzureCli);
                let tenant = "11111111-1111-1111-1111-111111111111".parse().unwrap();
                let error = context
                    .admit(
                        &cloud_terrastodon_auth_types::AuthenticationSelection::AzureBearer(
                            AzureBearerAuthenticationSelection {
                                account_id: context.account_id()?,
                                auth_source:
                                    cloud_terrastodon_auth_types::AzureBearerAuthSource::AzureCli,
                                tenant_id: tenant,
                            },
                        ),
                    )
                    .expect_err("headless admission must fail before any reusable result lookup");
                assert!(error.to_string().contains("headless"));
                let error = super::fetch_azure_bearer_access_token(
                    &context,
                    tenant,
                    cloud_terrastodon_auth_types::AzureCredentialResource::AzureDevOps,
                    &cancellation,
                )
                .await
                .expect_err("headless CLI authentication should fail locally");
                assert!(error.to_string().contains("headless"));
                eyre::Ok(())
            })
            .await
            .expect("test execution scope remains valid");
    }

    #[tokio::test]
    async fn placeholder_context_fails_before_token_acquisition() {
        CancellationToken::new()
            .cancellable_scope(|cancellation| async move {
                let error = super::fetch_azure_bearer_access_token(
                    &AuthContext::Unresolved,
                    "11111111-1111-1111-1111-111111111111".parse().unwrap(),
                    cloud_terrastodon_auth_types::AzureCredentialResource::AzureDevOps,
                    &cancellation,
                )
                .await
                .expect_err("placeholder authentication must not execute");
                assert!(error.to_string().contains("placeholder"));
                eyre::Ok(())
            })
            .await
            .expect("test execution scope remains valid");
    }

    #[tokio::test]
    async fn disabled_authentication_fails_before_token_acquisition() {
        CancellationToken::new()
            .cancellable_scope(|cancellation| async move {
                let context = AuthContext::None;
                let error = super::fetch_azure_bearer_access_token(
                    &context,
                    "11111111-1111-1111-1111-111111111111".parse().unwrap(),
                    cloud_terrastodon_auth_types::AzureCredentialResource::MicrosoftGraph,
                    &cancellation,
                )
                .await
                .expect_err("disabled authentication must not acquire a token");
                assert!(error.to_string().contains("auth source none"));
                eyre::Ok(())
            })
            .await
            .expect("test execution scope remains valid");
    }

    #[test]
    fn token_refresh_buffer_is_deterministic() -> eyre::Result<()> {
        let now = Timestamp::UNIX_EPOCH;
        let tenant = "22222222-2222-2222-2222-222222222222".parse::<AzureTenantId>()?;
        let token = AzureAccessToken {
            access_token: AzureBearerToken::new("access-token"),
            expires_on: now + SignedDuration::from_secs(TOKEN_REFRESH_BUFFER_SECONDS + 1),
            subscription: None,
            tenant,
            token_type: TokenType::Bearer,
        };
        assert!(super::is_token_fresh(&token, now));
        assert!(!super::is_token_fresh(
            &AzureAccessToken {
                expires_on: now + SignedDuration::from_secs(TOKEN_REFRESH_BUFFER_SECONDS),
                ..token
            },
            now
        ));
        Ok(())
    }
}
