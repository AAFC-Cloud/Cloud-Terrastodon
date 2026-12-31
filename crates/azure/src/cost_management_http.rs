use cloud_terrastodon_azure_types::AzureCostScope;
use cloud_terrastodon_azure_types::AzureTenantId;
use cloud_terrastodon_cache::CacheOperationOwner;
use cloud_terrastodon_execution::CloudTerrastodonExecutor;
use cloud_terrastodon_pathing::sanitize_windows_path_component;
use cloud_terrastodon_rest::RestHttpError;
use cloud_terrastodon_rest::RestRequest;
use eyre::Result;
use eyre::ensure;
use facet::Facet;
use http::StatusCode;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;
use tracing::warn;
use url::Url;

pub(crate) const COST_MANAGEMENT_API_VERSION: &str = "2023-11-01";
pub(crate) const COST_MANAGEMENT_CACHE_TTL: Duration = Duration::from_secs(300);
const COST_MANAGEMENT_RETRY_BUFFER: Duration = Duration::from_secs(1);
const COST_MANAGEMENT_MAX_THROTTLE_RETRIES: usize = 3;

/// Build the readable, filesystem-safe cache directory prefix for a tenant and cost scope.
pub(crate) fn cost_scope_cache_path(tenant_id: AzureTenantId, scope: &AzureCostScope) -> PathBuf {
    let mut path = PathBuf::from("az/arm/tenant")
        .join(tenant_id.to_string())
        .join("cost-management");
    for segment in scope.cache_scope_segments() {
        path.push(sanitize_windows_path_component(&segment));
    }
    path
}

/// Ensure a continuation `nextLink` URL stays on the same public-cloud ARM collection
/// so the caller's bearer token is never forwarded to another host or scope.
pub(crate) fn validate_arm_collection_url(
    url: &Url,
    collection_path: &str,
    operation_label: &str,
) -> Result<()> {
    ensure!(
        url.scheme() == "https"
            && url.host_str() == Some("management.azure.com")
            && url.port_or_known_default() == Some(443)
            && url.username().is_empty()
            && url.password().is_none()
            && url.fragment().is_none()
            && url.path().eq_ignore_ascii_case(collection_path),
        "{operation_label} continuation URL leaves the selected ARM collection"
    );
    Ok(())
}

/// Execute a cached Cost Management REST request with bounded retries on HTTP 429
/// or `x-ms-ratelimit-microsoft.costmanagement-clienttype-retry-after` responses.
pub(crate) async fn receive_cost_management_cached<T, Owner>(
    request: RestRequest,
    executor: &CloudTerrastodonExecutor,
) -> Result<Arc<T>>
where
    T: Facet<'static> + Send + Sync + 'static,
    Owner: 'static,
{
    let cancellation = executor.cancellation();
    let mut retries = 0usize;

    loop {
        cancellation.bail_if_cancelled()?;
        match request
            .clone()
            .receive_cached::<T>(executor, CacheOperationOwner::of::<Owner>())
            .await
        {
            Ok(parsed) => return Ok(parsed),
            Err(error) => {
                if let Some(http_error) = error.downcast_ref::<RestHttpError>()
                    && is_cost_management_throttled(http_error)
                    && retries < COST_MANAGEMENT_MAX_THROTTLE_RETRIES
                {
                    retries += 1;
                    let delay = http_error
                        .headers
                        .retry_after()
                        .unwrap_or(COST_MANAGEMENT_RETRY_BUFFER)
                        + COST_MANAGEMENT_RETRY_BUFFER;
                    warn!(
                        attempt = retries,
                        max_attempts = COST_MANAGEMENT_MAX_THROTTLE_RETRIES,
                        reset_in = %humantime::format_duration(delay),
                        "Retrying throttled Cost Management request"
                    );
                    cancellation
                        .cancellable_scope(|_| async {
                            tokio::time::sleep(delay).await;
                            eyre::Ok(())
                        })
                        .await?;
                    continue;
                }
                return Err(error);
            }
        }
    }
}

pub(crate) fn is_cost_management_throttled(error: &RestHttpError) -> bool {
    error.status == StatusCode::TOO_MANY_REQUESTS || error.headers.retry_after().is_some()
}

#[cfg(test)]
mod tests {
    use super::*;
    use cloud_terrastodon_rest::RestResponseHeaders;
    use http::HeaderMap;
    use http::HeaderValue;

    #[test]
    fn identifies_cost_management_throttle_errors() {
        let mut headers = HeaderMap::new();
        headers.insert(
            "x-ms-ratelimit-microsoft.costmanagement-clienttype-retry-after",
            HeaderValue::from_static("2"),
        );

        let throttled_by_status = RestHttpError {
            status: StatusCode::TOO_MANY_REQUESTS,
            reason_phrase: Some("Too Many Requests".to_owned()),
            headers: RestResponseHeaders::from(&HeaderMap::new()),
        };
        let throttled_by_header = RestHttpError {
            status: StatusCode::SERVICE_UNAVAILABLE,
            reason_phrase: Some("Service Unavailable".to_owned()),
            headers: RestResponseHeaders::from(&headers),
        };
        let not_throttled = RestHttpError {
            status: StatusCode::BAD_REQUEST,
            reason_phrase: Some("Bad Request".to_owned()),
            headers: RestResponseHeaders::from(&HeaderMap::new()),
        };

        assert!(is_cost_management_throttled(&throttled_by_status));
        assert!(is_cost_management_throttled(&throttled_by_header));
        assert!(!is_cost_management_throttled(&not_throttled));
    }

    #[test]
    fn rejects_continuation_urls_leaving_selected_arm_collection() -> Result<()> {
        let path = "/subscriptions/11111111-1111-1111-1111-111111111111/providers/Microsoft.CostManagement/query";
        let valid: Url = format!("https://management.azure.com{path}?$skiptoken=next").parse()?;
        validate_arm_collection_url(&valid, path, "cost query")?;

        for bad in [
            format!("http://management.azure.com{path}"),
            format!("https://other.example{path}"),
            format!("https://management.azure.com:444{path}"),
            format!("https://user@management.azure.com{path}"),
            format!("https://management.azure.com{path}#frag"),
            format!(
                "https://management.azure.com{}",
                path.replace("111111111111", "222222222222")
            ),
        ] {
            assert!(validate_arm_collection_url(&bad.parse()?, path, "cost query").is_err());
        }
        Ok(())
    }
}
