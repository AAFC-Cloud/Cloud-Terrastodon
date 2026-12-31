use cloud_terrastodon_execution::CloudTerrastodonExecutor;
use eyre::Result;
use facet_value::Value;
use futures::StreamExt;
use futures::stream::BoxStream;
use futures::stream::FuturesUnordered;
use std::collections::BTreeMap;
use tokio::sync::mpsc::Sender;

pub const DEFAULT_STREAM_MAP_CONCURRENCY: usize = 8;
/// None separates replay and live data. Never let a live completion pass the boundary.
/// The sink owns the consumer lease. Closing it stops admission and drains all siblings.
pub async fn drive<F: Future<Output = Result<Option<Value>>>>(
    mut input: BoxStream<'_, Result<Option<Value>>>,
    output: Sender<Result<Option<Value>>>,
    executor: &CloudTerrastodonExecutor,
    limit: usize,
    stable: bool,
    map: impl Fn(CloudTerrastodonExecutor, Value) -> F,
) {
    let mut ready = BTreeMap::new();
    let (mut admitted, mut emitted) = (0usize, 0usize);
    let (mut boundary, mut done) = (false, false);
    let (_, group) = executor.with_async_child_scope(|group| async move {
        let mut active = FuturesUnordered::new();
        let result: Result<()> = async {
            loop {
                if active.is_empty() && done { break; }
                let permit = tokio::select! {
                    _ = group.cancellation().cancelled() => break,
                    permit = output.reserve() => match permit { Ok(p) => p, Err(_) => break }
                };
                if active.is_empty() && boundary {
                    permit.send(Ok(None));
                    boundary = false;
                    continue;
                }
                tokio::select! {
                    biased;
                    _ = group.cancellation().cancelled() => break,
                    _ = output.closed() => break,
                    Some(result) = active.next(), if !active.is_empty() => {
                        let (index, row) = result?;
                        ready.insert(if stable { index } else { emitted }, row);
                        drop(permit);
                        while let Some(row) = ready.remove(&emitted) {
                            emitted += 1;
                            if let Some(value) = row {
                                tokio::select! {
                                    _ = group.cancellation().cancelled() => return Ok(()),
                                    sent = output.send(Ok(Some(value))) => if sent.is_err() { return Ok(()) }
                                }
                            }
                        }
                    },
                    item = input.next(), if !done && !boundary && admitted - emitted < limit => {
                        match item.transpose()? {
                            None => done = true,
                            Some(None) => boundary = true,
                            Some(Some(value)) => {
                                let index = admitted;
                                admitted += 1;
                                let map = &map;
                                let (_, row_work) =
                                    group.with_async_child_scope(move |child| async move {
                                        eyre::Ok((index, map(child, value).await?))
                                    });
                                active.push(row_work);
                            }
                        }
                    }
                }
            }
            Ok(())
        }.await;
        drop(input);
        if !active.is_empty() {
group.cancellation().request_cancel("stream stage stopped");
}
        while active.next().await.is_some(){}
        if let Err(error) = result {
            tokio::select! {
                _ = executor.cancellation().cancelled() => {},
                _ = output.send(Err(error)) => {}
            }
        }
        eyre::Ok(())
    });

    let _ = group.await;
}
#[cfg(test)]
mod tests {
    use super::*;
    use cloud_terrastodon_cache::WorkCache;
    use cloud_terrastodon_execution::AnonymousAuthenticationProvider;
    use futures::stream;
    use std::sync::Arc;
    use std::sync::Mutex;
    use std::sync::atomic::AtomicUsize;
    use std::sync::atomic::Ordering;
    use teamy_cancellation::CancellationToken;
    use tokio::sync::Semaphore;
    use tokio::sync::mpsc;
    #[tokio::test]
    async fn blocked_sink_and_draining() -> Result<()> {
        for mode in 0..3 {
            let token = CancellationToken::new();
            token
                .with_async_scope(async |scope| {
                    let executor = CloudTerrastodonExecutor::new(
                        WorkCache::temporary()?,
                        Arc::new(AnonymousAuthenticationProvider),
                        scope,
                    );
                    let count = AtomicUsize::new(0);
                    let drained = AtomicUsize::new(0);
                    let gate = Semaphore::new(0);
                    let (tx, mut rx) = mpsc::channel(1);
                    let rows = stream::iter(0..20u32)
                        .map(|n| {
                            count.fetch_add(1, Ordering::SeqCst);
                            eyre::Ok(Some(Value::from(n)))
                        })
                        .boxed();
                    let work = drive(rows, tx, &executor, 2, true, |child, value| {
                        let gate = &gate;
                        let drained = &drained;
                        async move {
                            if mode == 1 && value == Value::from(1u32) {
                                eyre::bail!("bad row");
                            }
                            child
                                .cancellation()
                                .deferred("finish row", |_| async {
                                    gate.acquire().await?.forget();
                                    drained.fetch_add(1, Ordering::SeqCst);
                                    eyre::Ok(Some(value))
                                })
                                .await
                        }
                    });
                    tokio::pin!(work);
                    assert!(futures::poll!(&mut work).is_pending());
                    assert_eq!(count.load(Ordering::SeqCst), 2);
                    if mode == 2 {
                        token.request_cancel("test");
                        assert!(futures::poll!(&mut work).is_pending());
                    }
                    gate.add_permits(2);
                    if mode == 0 {
                        assert!(futures::poll!(&mut work).is_pending());
                        assert_eq!(count.load(Ordering::SeqCst), 2);
                        rx.close();
                    }
                    work.await;
                    if mode == 1 {
                        assert!(rx.recv().await.unwrap().is_err());
                    }
                    assert_eq!(
                        drained.load(Ordering::SeqCst),
                        if mode == 1 { 1 } else { 2 }
                    );
                    eyre::Ok(())
                })
                .await?;
        }
        Ok(())
    }

    #[tokio::test]
    async fn cancelling_drive_polls_active_rows_cooperatively_through_cleanup() -> Result<()> {
        let token = CancellationToken::new();
        let cancel = token.clone();
        token
            .with_async_scope(async move |scope| {
                let executor = CloudTerrastodonExecutor::new(
                    WorkCache::temporary()?,
                    Arc::new(AnonymousAuthenticationProvider),
                    scope,
                );
                let (started_tx, started_rx) = tokio::sync::oneshot::channel();
                let started = Mutex::new(Some(started_tx));
                let cleaned_up = AtomicUsize::new(0);
                let (tx, _rx) = mpsc::channel(1);
                let rows = stream::iter([eyre::Ok(Some(Value::from("speak me")))]).boxed();
                let work = drive(rows, tx, &executor, 1, true, |child, _value| {
                    let started = &started;
                    let cleaned_up = &cleaned_up;
                    async move {
                        if let Some(tx) = started.lock().unwrap().take() {
                            let _ = tx.send(());
                        }
                        child.cancellation().cancelled().await;
                        // Simulate sending Cancel and awaiting provider drain without `deferred`.
                        tokio::task::yield_now().await;
                        cleaned_up.fetch_add(1, Ordering::SeqCst);
                        child.cancellation().bail_if_cancelled()?;
                        eyre::Ok(None)
                    }
                });
                let trigger = async move {
                    started_rx.await.unwrap();
                    cancel.request_cancel("user stopped playback");
                };
                tokio::join!(work, trigger);
                assert_eq!(cleaned_up.load(Ordering::SeqCst), 1);
                eyre::Ok(())
            })
            .await
    }
}
