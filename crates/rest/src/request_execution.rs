use crate::RequestHeaders;
use crate::RestService;
use cloud_terrastodon_auth_types::AuthenticationSelection;
use cloud_terrastodon_auth_types::Authorization;
use cloud_terrastodon_auth_types::AzureBearerAuthenticationSelection;
use cloud_terrastodon_auth_types::AzureCredentialResource;
use cloud_terrastodon_execution::CloudTerrastodonExecutor;
use eyre::Result;
use eyre::ensure;
use http::Method;
use reqwest::ClientBuilder;
use reqwest::Response;
use reqwest::Url;
use reqwest::header::AUTHORIZATION;
use reqwest::header::CONTENT_TYPE;
use reqwest::header::COOKIE;
use reqwest::header::SET_COOKIE;
use reqwest::tls::Version;
use std::net::IpAddr;
use std::net::SocketAddr;
use std::time::Duration;
use tracing::debug;

pub async fn read_optional_body(body: Option<String>) -> Result<Option<String>> {
    let Some(body) = body else {
        return Ok(None);
    };
    if let Some(file_path) = body.strip_prefix('@') {
        Ok(Some(std::fs::read_to_string(file_path)?))
    } else {
        Ok(Some(body))
    }
}

/// Execute one service exchange using only the executor's admitted credentials.
/// Request bodies, response decoding and artifact policy are owned by RestRequest.
#[allow(
    clippy::too_many_arguments,
    reason = "HTTP payload, timeout, authentication, and execution are separate transport inputs"
)]
pub async fn execute_rest_request(
    service: RestService,
    method: Method,
    url: Url,
    body: Option<String>,
    headers: Option<RequestHeaders>,
    transport_timeout: Option<Duration>,
    selection: &AuthenticationSelection,
    executor: &CloudTerrastodonExecutor,
) -> Result<Response> {
    match (service, selection) {
        (
            RestService::AzureRetailPrices | RestService::Ollama,
            AuthenticationSelection::Anonymous,
        )
        | (
            RestService::AzureDevOps,
            AuthenticationSelection::AzureDevOpsPersonalAccessToken { .. },
        )
        | (RestService::BmcHelix, AuthenticationSelection::BmcHelix { .. })
        | (
            RestService::BmcHelixInnovationSuite,
            AuthenticationSelection::BmcHelixInnovationSuite { .. },
        ) => {}
        (RestService::AzureRetailPrices, _) => {
            eyre::bail!("the public retail-price service requires anonymous authentication");
        }
        (RestService::Ollama, _) => {
            eyre::bail!("Ollama requests require anonymous authentication");
        }
        (RestService::BmcHelix | RestService::BmcHelixInnovationSuite, _) => {
            eyre::bail!("Helix requests require an explicitly selected Helix account");
        }
        (_, AuthenticationSelection::AzureBearer(AzureBearerAuthenticationSelection { .. })) => {}
        _ => {
            eyre::bail!("the selected authentication cannot authorize this REST service");
        }
    }
    ensure!(
        !matches!(
            service,
            RestService::BmcHelix | RestService::BmcHelixInnovationSuite
        ) || url.scheme() == "https",
        "Helix requests require HTTPS"
    );
    ensure!(
        service != RestService::BmcHelixInnovationSuite || url.path().starts_with("/api/rx/"),
        "Innovation Suite authorization requires an Innovation Suite API route"
    );
    ensure!(
        service != RestService::Ollama
            || url.host_str().is_some_and(|host| {
                host == "localhost"
                    || host
                        .trim_matches(['[', ']'])
                        .parse::<IpAddr>()
                        .is_ok_and(|address| address.is_loopback())
            }),
        "Ollama requests require a loopback host"
    );
    // Public lower-level callers retain admission before HTTP contact, including
    // the unauthenticated request which obtains an ACR challenge.
    executor.admit(selection)?;
    executor.validate_authentication_target(selection, &url)?;
    if service == RestService::AzureContainerRegistry {
        return crate::container_registry_request_execution::execute_container_registry_request(
            method,
            url,
            body,
            headers,
            transport_timeout,
            selection,
            executor,
        )
        .await;
    }
    let headers = headers
        .map(|headers| headers.to_header_map())
        .transpose()?
        .unwrap_or_default();
    ensure!(
        !headers.contains_key(AUTHORIZATION)
            && (service != RestService::BmcHelixInnovationSuite || !headers.contains_key(COOKIE)),
        "REST authorization must come from the executor's selected credential provider"
    );
    executor.cancellable_scope(|child| async move {
        let authorization = match service {
            RestService::AzureRetailPrices | RestService::Ollama => Authorization::Anonymous,
            RestService::AzureDevOps => child.authorization(selection, AzureCredentialResource::AzureDevOps).await?,
            RestService::MicrosoftGraph => child.authorization(selection, AzureCredentialResource::MicrosoftGraph).await?,
            RestService::AzureResourceManager => child.authorization(selection, AzureCredentialResource::AzureResourceManager).await?,
            RestService::AzureKeyVault => child.authorization(selection, AzureCredentialResource::AzureKeyVault).await?,
            RestService::AzureContainerRegistry => {
                eyre::bail!("Container Registry requires its challenge exchange");
            }
            RestService::BmcHelix | RestService::BmcHelixInnovationSuite => {
                child.bmc_helix_authorization(selection, &url)?
            }
        };
        ensure!(matches!((selection, &authorization),
            (AuthenticationSelection::Anonymous, Authorization::Anonymous)
            | (AuthenticationSelection::AzureBearer(AzureBearerAuthenticationSelection {.. }), Authorization::Bearer(_))
            | (AuthenticationSelection::AzureDevOpsPersonalAccessToken { .. }, Authorization::PersonalAccessToken(_))
            | (AuthenticationSelection::BmcHelix { .. } | AuthenticationSelection::BmcHelixInnovationSuite { .. }, Authorization::BmcHelix(_))),
            "the credential provider returned authorization inconsistent with the request selection");
        child.cancellation().bail_if_cancelled()?;
        debug!(?method, %url, ?service, network_request = true, "Executing REST request");
        let has_content_type = headers.contains_key(CONTENT_TYPE);
        // A redirect can move to another organization on the same host. Keep
        // credential delivery within the destination validated above.
        let mut client = ClientBuilder::new()
            .min_tls_version(Version::TLS_1_2)
            .redirect(reqwest::redirect::Policy::none());
        if service == RestService::Ollama {
            client = client
                .no_proxy()
                .resolve("localhost", SocketAddr::from(([127, 0, 0, 1], 0)));
        }
        let mut request = client.build()?.request(method, url).headers(headers);
        if let Some(timeout) = transport_timeout {
            request = request.timeout(timeout);
        }
        if let Some(header) = authorization.header() {
            request = request.header(AUTHORIZATION, header);
        }
        if service == RestService::BmcHelixInnovationSuite {
            request = request.header("Suppress-Token-Refresh", "true");
        }
        if let Some(body) = body {
            if !has_content_type {
                request = request.header(CONTENT_TYPE, "application/json");
            }
            request = request.body(body);
        }
        let mut response = request.send().await?;
        if service == RestService::BmcHelixInnovationSuite {
            // Response headers are retained in REST diagnostics and artifacts.
            response.headers_mut().remove(SET_COOKIE);
        }
        Ok(response)
    }).await
}

#[cfg(test)]
mod tests {
    use super::*;
    use cloud_terrastodon_auth_types::AzureBearerAuthSource;
    use cloud_terrastodon_cache::WorkCache;
    use cloud_terrastodon_execution::AnonymousAuthenticationProvider;
    use std::sync::Arc;
    use teamy_cancellation::CancellationToken;

    #[tokio::test]
    async fn disabled_authentication_rejects_before_any_service_contact() -> Result<()> {
        CancellationToken::new()
            .cancellable_scope(|scope| async move {
                let executor = CloudTerrastodonExecutor::new(
                    WorkCache::temporary()?,
                    Arc::new(AnonymousAuthenticationProvider),
                    scope,
                );
                let selection =
                    AuthenticationSelection::AzureBearer(AzureBearerAuthenticationSelection {
                        account_id: "11111111-1111-1111-1111-111111111111"
                            .parse()
                            .expect("synthetic account ID"),
                        auth_source: AzureBearerAuthSource::AzureCli,
                        tenant_id: "11111111-1111-1111-1111-111111111111".parse()?,
                    });
                for service in [
                    RestService::AzureResourceManager,
                    RestService::MicrosoftGraph,
                    RestService::AzureDevOps,
                    RestService::AzureKeyVault,
                    RestService::AzureContainerRegistry,
                ] {
                    let error = execute_rest_request(
                        service,
                        Method::GET,
                        Url::parse("file:///synthetic-no-request")?,
                        None,
                        None,
                        None,
                        &selection,
                        &executor,
                    )
                    .await
                    .expect_err("disabled authentication must fail before transport");
                    assert!(error.to_string().contains("anonymous"));
                }
                Ok(())
            })
            .await
    }
}
