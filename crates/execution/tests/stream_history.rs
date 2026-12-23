use cloud_terrastodon_execution::StreamEnd;
use cloud_terrastodon_execution::StreamHistory;
use teamy_cancellation::CancellationToken;

#[tokio::test]
async fn stream_cancellation_preserves_pending_data_for_each_reader() -> eyre::Result<()> {
    let token = CancellationToken::new();
    let (writer, history) = StreamHistory::open(token.clone());
    let mut a = history.subscribe();
    writer.append(vec![1, 2])?;
    assert_eq!(a.next().await.as_deref(), Some(&1));
    let mut b = history.subscribe();
    let mut tail = history.new_items();
    history.cancel();
    assert!(token.is_cancelled());
    writer.finish(StreamEnd::Cancelled);
    assert_eq!(a.next().await.as_deref(), Some(&2));
    assert_eq!(b.next().await.as_deref(), Some(&1));
    assert_eq!(b.next().await.as_deref(), Some(&2));
    assert!(tail.next().await.is_none());
    assert!(b.next().await.is_none());
    assert_eq!(history.end(), Some(StreamEnd::Cancelled));
    Ok(())
}

#[tokio::test]
async fn stream_aliases_subscribe_without_duplicating_production() -> eyre::Result<()> {
    let token = CancellationToken::new();
    let (writer, history) = StreamHistory::open(token.clone());
    let alias = history.clone();
    writer.append(vec!["a"])?;
    let mut tail = alias.new_items();
    let snapshot = history.snapshot();
    drop(history);
    drop(alias);
    assert!(!token.is_cancelled());
    writer.append(vec!["b"])?;
    assert_eq!(snapshot.len(), 1);
    assert_eq!(tail.next().await.as_deref(), Some(&"b"));
    drop(tail);
    assert!(token.is_cancelled());
    Ok(())
}

#[tokio::test]
async fn stream_failed_producer_wakes_waiter_and_keeps_history() -> eyre::Result<()> {
    let (writer, history) = StreamHistory::open(CancellationToken::new());
    writer.append(vec![1])?;
    let mut tail = history.new_items();
    let waiting = tokio::spawn(async move { tail.next().await });
    tokio::task::yield_now().await;
    drop(writer);
    assert!(waiting.await?.is_none());
    assert_eq!(history.snapshot()[0].as_ref(), &1);
    assert!(matches!(history.end(), Some(StreamEnd::Failed(_))));
    Ok(())
}
