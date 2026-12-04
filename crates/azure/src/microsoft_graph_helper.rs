use cloud_terrastodon_auth_types::AzureBearerAuthenticationSelection;
use cloud_terrastodon_azure_types::MicrosoftGraphResponse;
use cloud_terrastodon_cache::CacheKey;
use cloud_terrastodon_cache::CacheOperationOwner;
use cloud_terrastodon_command::FromCommandOutput;
use cloud_terrastodon_execution::CloudTerrastodonExecutor;
use cloud_terrastodon_execution::CollectionProgress;
use cloud_terrastodon_rest::RequestHeaders;
use cloud_terrastodon_rest::RestHttpError;
use cloud_terrastodon_rest::RestRequest;
use eyre::Report;
use eyre::Result;
use http::StatusCode;
use std::sync::Arc;
use std::time::Duration;
use std::time::Instant;
use url::Url;
/// Fetch a resource or all pages of a [Microsoft Graph collection](https://learn.microsoft.com/graph/paging).
pub struct MicrosoftGraphHelper {
    pub url: String,
    pub cache_key: Option<CacheKey>,
    pub authentication: AzureBearerAuthenticationSelection,
    pub headers: Option<RequestHeaders>,
}
impl MicrosoftGraphHelper {
    const MAX_THROTTLE_RETRIES: u32 = 3;

    pub fn new(
        url: impl ToString,
        cache_key: Option<CacheKey>,
        authentication: AzureBearerAuthenticationSelection,
    ) -> Self {
        MicrosoftGraphHelper {
            url: url.to_string(),
            cache_key,
            authentication,
            headers: None,
        }
    }

    pub fn add_headers(mut self, headers: RequestHeaders) -> Self {
        self.headers = Some(match self.headers.take() {
            Some(existing) => existing.merge(headers),
            None => headers,
        });
        self
    }

    pub fn with_consistency_level_eventual(self) -> Result<Self> {
        let consistency_level = RequestHeaders::from_header("ConsistencyLevel", "eventual")?;
        Ok(self.add_headers(consistency_level))
    }

    /// Configure a [tokenized display-name query](https://learn.microsoft.com/graph/search-query-parameter#use-search-on-directory-object-collections).
    pub(crate) fn for_display_name_search(
        mut url: Url,
        search_term: &str,
        cache_key: Option<CacheKey>,
        authentication: AzureBearerAuthenticationSelection,
    ) -> Result<Self> {
        let escaped = search_term.replace('\\', "\\\\").replace('"', "\\\"");
        url.query_pairs_mut()
            .append_pair("$search", &format!(r#""displayName:{escaped}""#));
        // The v1.0 search preference lets Graph handle percent-encoded ampersands.
        // https://learn.microsoft.com/graph/known-issues#search-for-directory-objects-fails-for-encoded-ampersand--character
        Ok(Self::new(url, cache_key, authentication)
            .with_consistency_level_eventual()?
            .add_headers(RequestHeaders::from_header("Prefer", "legacySearch=false")?))
    }

    fn get_request(&self, url: &str) -> Result<RestRequest> {
        let mut request =
            RestRequest::new(http::Method::GET, url)?.authentication(self.authentication.into());
        request.cache_key = self.cache_key.clone();
        request.headers = self.headers.clone();
        Ok(request)
    }

    /// Share the decoded resource with the cache and other callers.
    pub async fn fetch_one<T: FromCommandOutput + Sync>(
        self,
        executor: &CloudTerrastodonExecutor,
    ) -> Result<Arc<T>> {
        let request = self.get_request(&self.url)?;
        if request.cache_key.is_some() {
            request
                .receive_cached::<T>(executor, CacheOperationOwner::of::<MicrosoftGraphHelper>())
                .await
        } else {
            request.receive::<T>(executor).await.map(Arc::new)
        }
    }

    /// Share decoded items across callers while assembling each paginated inventory.
    /// This doesn't handle 'singleton' responses like https://graph.microsoft.com/v1.0/me
    /// Throttled pages retry up to three times following Microsoft's
    /// [Graph throttling guidance](https://learn.microsoft.com/en-us/graph/throttling#best-practices-to-handle-throttling).
    pub async fn fetch_all<T: FromCommandOutput + Sync>(
        &self,
        executor: &CloudTerrastodonExecutor,
    ) -> Result<Vec<Arc<T>>> {
        match self.fetch_all_once(executor).await {
            Ok(results) => Ok(results),
            Err((error, true)) if Self::throttled_response(&error).is_none() => {
                let Some(cache_key) = self.cache_key.as_ref() else {
                    return Err(error);
                };

                tracing::debug!(
                    %error,
                    scope = ?cache_key.scope,
                    "Invalidating paginated Microsoft Graph cache before retry"
                );
                // Invalidation also advances any active aggregate's generation.
                // A successful retry is usable by this caller but is not published
                // under that obsolete generation. The next invocation can assemble
                // a reusable aggregate from the fresh pages without another fetch.
                executor.cancellation().bail_if_cancelled()?;
                executor
                    .cache()?
                    .invalidate(&cache_key.scope, executor.cancellation())
                    .await?;
                self.fetch_all_once(executor)
                    .await
                    .map_err(|(retry_error, _)| {
                        retry_error
                            .wrap_err("cached retry after invalidating Graph continuation failed")
                    })
            }
            Err((error, _)) => Err(error),
        }
    }

    async fn fetch_all_once<T: FromCommandOutput + Sync>(
        &self,
        executor: &CloudTerrastodonExecutor,
    ) -> std::result::Result<Vec<Arc<T>>, (eyre::Report, bool)> {
        let mut results = Vec::new();
        let mut next_link = Some(self.url.clone());
        let mut request_index = 0;
        let mut total = None;
        let started_at = Instant::now();
        loop {
            executor
                .cancellation()
                .bail_if_cancelled()
                .map_err(|error| (eyre::Report::from(error), false))?;
            let Some(url) = next_link.take() else {
                break;
            };

            let mut request = self
                .get_request(&url)
                .map_err(|error| (error, request_index > 0))?;
            if let Some(ref cache_key) = self.cache_key {
                request.cache_key = Some(
                    cache_key
                        .join(request_index.to_string())
                        .map_err(|error| (error, false))?,
                );
            }

            let response = Self::receive_collection_page::<T>(request, executor)
                .await
                .map_err(|error| (error, request_index > 0))?;
            executor.report_collection_page(request_index, &response);
            request_index += 1;

            let received_this_page = response.value.len();
            total = response.count.or(total);

            // Update next link for pagination
            next_link = response.next_link.clone();

            // Update results
            results.extend(response.value.iter().cloned());

            let time_remaining = total
                .and_then(|total| total.checked_sub(results.len()))
                .filter(|remaining| *remaining > 0 && !results.is_empty())
                .map(|remaining| {
                    started_at
                        .elapsed()
                        .mul_f64(remaining as f64 / results.len() as f64)
                })
                .unwrap_or(Duration::ZERO);
            executor.report_progress(CollectionProgress {
                total,
                accumulated: results.len(),
                received_this_page,
                time_remaining,
            });
        }
        Ok(results)
    }

    async fn receive_collection_page<T: FromCommandOutput + Sync>(
        request: RestRequest,
        executor: &CloudTerrastodonExecutor,
    ) -> Result<Arc<MicrosoftGraphResponse<Arc<T>>>> {
        let mut retries = 0;
        loop {
            executor.cancellation().bail_if_cancelled()?;
            let response = if request.cache_key.is_some() {
                request
                    .clone()
                    .receive_cached(executor, CacheOperationOwner::of::<MicrosoftGraphHelper>())
                    .await
            } else {
                request.clone().receive(executor).await.map(Arc::new)
            };
            let Err(error) = &response else {
                return response;
            };
            let Some(delay) = Self::throttle_retry_delay(error, retries) else {
                return response;
            };
            retries += 1;
            tracing::warn!(
                attempt = retries,
                max_attempts = Self::MAX_THROTTLE_RETRIES,
                delay = %humantime::format_duration(delay),
                "Waiting to retry a throttled Microsoft Graph page"
            );
            executor
                .cancellation()
                .cancellable_scope(|_| async {
                    tokio::time::sleep(delay).await;
                    eyre::Ok(())
                })
                .await?;
        }
    }

    fn throttled_response(error: &Report) -> Option<&RestHttpError> {
        error
            .downcast_ref::<RestHttpError>()
            .filter(|response| response.status == StatusCode::TOO_MANY_REQUESTS)
    }

    fn throttle_retry_delay(error: &Report, retries: u32) -> Option<Duration> {
        if retries >= Self::MAX_THROTTLE_RETRIES {
            return None;
        }
        let response = Self::throttled_response(error)?;
        Some(
            response
                .headers
                .retry_after()
                .unwrap_or_else(|| Duration::from_secs(2u64.pow(retries))),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_authentication::test_authentication;
    use cloud_terrastodon_command::CancellationToken;

    #[test]
    fn retries_throttled_pages_after_the_service_delay_or_exponential_backoff() {
        let throttled = RestHttpError {
            status: StatusCode::TOO_MANY_REQUESTS,
            reason_phrase: None,
            headers: [("Retry-After", ["9"])].into(),
        };
        let reported = Report::new(throttled.clone()).wrap_err("decoding collection page");
        assert_eq!(
            MicrosoftGraphHelper::throttle_retry_delay(&reported, 1),
            Some(Duration::from_secs(9)),
        );
        let missing_delay = Report::new(RestHttpError {
            headers: Default::default(),
            ..throttled.clone()
        });
        let delays = (0..=MicrosoftGraphHelper::MAX_THROTTLE_RETRIES)
            .map(|retries| MicrosoftGraphHelper::throttle_retry_delay(&missing_delay, retries))
            .collect::<Vec<_>>();
        assert_eq!(
            delays,
            [
                Some(Duration::from_secs(1)),
                Some(Duration::from_secs(2)),
                Some(Duration::from_secs(4)),
                None,
            ]
        );
        let other_status = Report::new(RestHttpError {
            status: StatusCode::SERVICE_UNAVAILABLE,
            ..throttled
        });
        assert!(MicrosoftGraphHelper::throttle_retry_delay(&other_status, 0).is_none());
    }

    #[test]
    fn consistency_level_eventual_adds_the_expected_header() -> Result<()> {
        CancellationToken::new().with_scope(|_cancellation| {
            let helper = MicrosoftGraphHelper::new(
                "https://graph.microsoft.com/v1.0/users",
                None,
                test_authentication(),
            )
            .add_headers(
                RequestHeaders::from_header_lines(["X-Test: value"])
                    .expect("the test header is valid")
                    .expect("the test header is always present"),
            )
            .with_consistency_level_eventual()
            .expect("valid consistency header");

            let headers = helper
                .headers
                .expect("the consistency level header should be configured")
                .to_header_map()?;
            assert_eq!(
                headers
                    .get("ConsistencyLevel")
                    .and_then(|value| value.to_str().ok()),
                Some("eventual")
            );
            assert_eq!(
                headers.get("X-Test").and_then(|value| value.to_str().ok()),
                Some("value")
            );
            Ok(())
        })
    }
}
