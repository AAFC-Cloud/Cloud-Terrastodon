use eyre::Result;
use std::future::Future;
use std::time::Duration;
use teamy_cancellation::CancellationScope;

/// Shared polling interval for domains without a native change notification.
pub(crate) const EVENT_POLL_INTERVAL: Duration = Duration::from_millis(150);

/// Wait until `probe` reports an actual change.
///
/// A probe returns `None` while the observed state is unchanged. Returning the
/// same state periodically would produce duplicate events, so only `Some`
/// advances the subscription. Cancellation is checked before each probe and
/// after each wait.
pub(crate) async fn wait_for_change<T, F, Fut>(scope: &CancellationScope, mut probe: F) -> Result<T>
where
    F: FnMut() -> Fut,
    Fut: Future<Output = Result<Option<T>>>,
{
    loop {
        scope.bail_if_cancelled()?;
        if let Some(value) = probe().await? {
            return Ok(value);
        }
        tokio::time::sleep(EVENT_POLL_INTERVAL).await;
    }
}

/// Wait on a synchronous source until `probe` reports an actual change.
///
/// Keeping the probe synchronous lets it own mutable cursors without lending
/// them to a returned future.
pub(crate) async fn wait_for_change_sync<T>(
    scope: &CancellationScope,
    mut probe: impl FnMut() -> Result<Option<T>>,
) -> Result<T> {
    loop {
        scope.bail_if_cancelled()?;
        if let Some(value) = probe()? {
            return Ok(value);
        }
        tokio::time::sleep(EVENT_POLL_INTERVAL).await;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use eyre::eyre;
    use teamy_cancellation::CancellationToken;

    #[tokio::test]
    async fn a_subscription_returns_the_first_real_change() -> Result<()> {
        let token = CancellationToken::new();
        let mut observations = 0;
        let value = token
            .with_async_scope(async |scope| {
                wait_for_change(&scope, || {
                    observations += 1;
                    let current = observations;
                    async move { Ok((current == 3).then_some(current)) }
                })
                .await
            })
            .await?;
        assert_eq!(value, 3);
        Ok(())
    }

    #[tokio::test]
    async fn a_sync_subscription_returns_the_first_real_change() -> Result<()> {
        let token = CancellationToken::new();
        let mut observations = 0;
        let value = token
            .with_async_scope(async |scope| {
                wait_for_change_sync(&scope, || {
                    observations += 1;
                    Ok((observations == 2).then_some(observations))
                })
                .await
            })
            .await?;
        assert_eq!(value, 2);
        Ok(())
    }

    #[tokio::test]
    async fn a_cancelled_subscription_stops_waiting() -> Result<()> {
        let token = CancellationToken::new();
        let canceller = token.clone();
        tokio::spawn(async move {
            tokio::time::sleep(Duration::from_millis(20)).await;
            canceller.request_cancel("test cancellation");
        });
        let result = token
            .with_async_scope(async |scope| {
                wait_for_change::<(), _, _>(&scope, || async { Ok(None) }).await
            })
            .await;
        assert!(result.is_err_and(|error| error.to_string().contains("test cancellation")));
        Ok(())
    }

    #[tokio::test]
    async fn probe_errors_are_preserved() {
        let token = CancellationToken::new();
        let error = token
            .with_async_scope(async |scope| {
                wait_for_change::<(), _, _>(&scope, || async { Err(eyre!("unreadable source")) })
                    .await
            })
            .await
            .unwrap_err();
        assert!(error.to_string().contains("unreadable source"));
    }
}
