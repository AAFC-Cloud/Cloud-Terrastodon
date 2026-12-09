use crate::cost_management_response::CostManagementResponse;
use cloud_terrastodon_auth_types::AzureBearerAuthenticationSelection;
use cloud_terrastodon_azure_types::CostManagementQueryDefinition;
use cloud_terrastodon_azure_types::CostManagementQueryResult;
use cloud_terrastodon_execution::CloudTerrastodonExecutor;
use cloud_terrastodon_execution::ExecutionFuture;
use cloud_terrastodon_execution::Operation;
use cloud_terrastodon_execution::Peek;
use cloud_terrastodon_registry::ActionSubspaceSpec;
use cloud_terrastodon_registry::Effect;
use cloud_terrastodon_registry::SingleActionSubspace;
use cloud_terrastodon_rest::RestRequest;
use cloud_terrastodon_rest::RestResponseBody;
use cloud_terrastodon_rest::SerializableRestResponse;
use eyre::Context;
use facet::Facet;
use facet::Shape;
use http::StatusCode;
use std::borrow::Cow;
use std::time::Duration;
use tracing::warn;

const COST_MANAGEMENT_RETRY_BUFFER: Duration = Duration::from_secs(1);
const COST_MANAGEMENT_MAX_THROTTLE_RETRIES: usize = 3;

/// Query costs under the selected tenant's root management group.
/// [Cost Management query](https://learn.microsoft.com/en-us/rest/api/cost-management/query/usage?view=rest-cost-management-2021-10-01).
#[derive(Debug, Facet)]
pub struct AzureCostQueryRequest<'a> {
    pub authentication: AzureBearerAuthenticationSelection,
    pub query: Cow<'a, CostManagementQueryDefinition>,
}

impl Operation for AzureCostQueryRequest<'_> {
    type Subspace = SingleActionSubspace;
    type Output = CostManagementQueryResult;
    type Error = eyre::Report;

    const OPERATION_SHAPE: &'static Shape = <Self as Facet<'_>>::SHAPE;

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
        ActionSubspaceSpec::leaf(&[Effect::Read])
    }

    fn invoke<'exec>(
        self,
        executor: CloudTerrastodonExecutor,
    ) -> ExecutionFuture<'exec, Self::Output>
    where
        Self: 'exec,
        Self::Output: 'exec,
    {
        Box::pin(async move {
            let executor = executor.with_authentication_lease(&self.authentication.into())?;
            // The tenant root management-group ID is the explicit tenant ID:
            // https://learn.microsoft.com/en-us/azure/governance/management-groups/overview
            let url = format!(
                "https://management.azure.com/providers/Microsoft.Management/managementGroups/{}/providers/Microsoft.CostManagement/query?api-version=2021-10-01",
                self.authentication.tenant_id
            );
            let request = RestRequest::new(http::Method::POST, url.as_str())?
                .cancellation_safe()
                .authentication(self.authentication.into())
                .body(
                    facet_json::to_string_pretty(self.query.as_ref())
                        .wrap_err("Serializing Azure cost query request")?,
                );
            receive_cost_management_response(request, &executor).await
        })
    }
}
async fn receive_cost_management_response(
    request: RestRequest,
    executor: &CloudTerrastodonExecutor,
) -> eyre::Result<CostManagementQueryResult> {
    let cancellation = executor.cancellation();
    let mut retries = 0usize;

    loop {
        cancellation.bail_if_cancelled()?;
        let cache_key = request.cache_key.clone();
        let outcome = request
            .clone()
            .receive_raw_with_decoder(
                |response| {
                    if response.ok {
                        let parsed = facet_json::from_str::<CostManagementQueryResult>(
                            response.into_json_body()?.as_str(),
                        )
                        .wrap_err_with(|| {
                            format!(
                                "Deserializing REST response into {}",
                                std::any::type_name::<CostManagementQueryResult>()
                            )
                        })?;
                        Ok(CostManagementResponse::Parsed(parsed))
                    } else {
                        Ok(CostManagementResponse::Raw(response))
                    }
                },
                executor,
            )
            .await?;

        let response = match outcome {
            CostManagementResponse::Parsed(parsed) => return Ok(parsed),
            CostManagementResponse::Raw(response) => response,
        };

        if is_cost_management_throttled(&response) && retries < COST_MANAGEMENT_MAX_THROTTLE_RETRIES
        {
            retries += 1;
            if let Some(cache_key) = cache_key {
                executor
                    .cache()?
                    .invalidate(&cache_key.scope, executor.cancellation())
                    .await?;
            }
            let delay = response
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

        eyre::bail!(
            "REST call failed with status {}: {}{}",
            response.status.as_u16(),
            response.reason_phrase.as_deref().unwrap_or("Unknown error"),
            format_rest_error_body(&response.body)
        );
    }
}

fn is_cost_management_throttled(response: &SerializableRestResponse) -> bool {
    response.status == StatusCode::TOO_MANY_REQUESTS || response.headers.retry_after().is_some()
}

fn format_rest_error_body(body: &RestResponseBody) -> String {
    match body {
        RestResponseBody::Json(value) => format!("\nBody: {}", value.as_str()),
        RestResponseBody::Text(text) if text.trim().is_empty() => String::new(),
        RestResponseBody::Text(text) => format!("\nBody: {}", text.trim()),
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use http::HeaderMap;
    use http::HeaderValue;
    use http::StatusCode;

    #[test]
    fn identifies_cost_management_throttle_responses() {
        let mut headers = HeaderMap::new();
        headers.insert(
            "x-ms-ratelimit-microsoft.costmanagement-clienttype-retry-after",
            HeaderValue::from_static("2"),
        );

        let throttled_by_status = SerializableRestResponse::new(
            StatusCode::TOO_MANY_REQUESTS,
            &HeaderMap::new(),
            "{}".to_string(),
        );
        let throttled_by_header = SerializableRestResponse::new(
            StatusCode::SERVICE_UNAVAILABLE,
            &headers,
            "{}".to_string(),
        );
        let not_throttled = SerializableRestResponse::new(
            StatusCode::BAD_REQUEST,
            &HeaderMap::new(),
            "{}".to_string(),
        );

        assert!(is_cost_management_throttled(&throttled_by_status));
        assert!(is_cost_management_throttled(&throttled_by_header));
        assert!(!is_cost_management_throttled(&not_throttled));
    }
}

cloud_terrastodon_registry::register_thing!(AzureCostQueryRequest<'static>);
cloud_terrastodon_registry::register_operation!(AzureCostQueryRequest<'static>);
cloud_terrastodon_registry_execution::register_runtime_test!(
    AzureCostQueryRequest<'static>,
    name = "cost-query",
    uncached
);
