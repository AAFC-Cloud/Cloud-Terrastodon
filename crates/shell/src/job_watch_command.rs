use crate::JobEvent;
use crate::JobEventKind;
use crate::event_watch::EVENT_POLL_INTERVAL;
use crate::shell_stream::StreamSubscription;
use cloud_terrastodon_app::CliOutput;
use cloud_terrastodon_execution::CloudTerrastodonExecutor;
use eyre::Result;
use eyre::ensure;
use facet::Facet;
use jiff::Timestamp;

/// Follow one job until it finishes and return its actual changes.
///
/// Items before `--after` are skipped, so a previous watch's item count can be
/// used as a cursor. Progress and the terminal outcome are reported once each.
#[derive(Debug, Clone, Facet)]
pub struct JobWatchCommand {
    /// Job ID from `job list`.
    #[facet(figue::positional)]
    pub id: String,
    /// Skip this many leading stream items.
    #[facet(figue::named, default)]
    pub after: u64,
}

impl JobWatchCommand {
    pub(crate) async fn invoke(
        &self,
        subscription: StreamSubscription,
        executor: &CloudTerrastodonExecutor,
    ) -> Result<CliOutput> {
        let after = usize::try_from(self.after)?;
        let count = subscription.item_count();
        ensure!(
            after <= count,
            "unknown job offset {after}; the job has {count} items"
        );
        let mut emitted = after;
        let mut progress = None;
        let mut events = Vec::new();
        loop {
            executor.cancellation().bail_if_cancelled()?;
            subscription.check_lease()?;
            for batch in subscription.batches() {
                let start = emitted.max(batch.first);
                let end = batch.first + batch.values.len();
                for index in start..end {
                    events.push(JobEvent {
                        index: index as u64,
                        timestamp: batch.received_at,
                        kind: JobEventKind::Item {
                            index: index as u64,
                        },
                    });
                }
                emitted = emitted.max(end);
            }
            let current_progress = subscription.progress();
            if current_progress != progress {
                progress = current_progress;
                if let Some((items, bytes)) = current_progress {
                    events.push(JobEvent {
                        index: emitted as u64,
                        timestamp: Timestamp::now(),
                        kind: JobEventKind::Progress { items, bytes },
                    });
                }
            }
            if let Some(end) = subscription.end() {
                let kind = match end {
                    cloud_terrastodon_execution::StreamEnd::Completed => JobEventKind::Completed,
                    cloud_terrastodon_execution::StreamEnd::Cancelled => JobEventKind::Cancelled,
                    cloud_terrastodon_execution::StreamEnd::Failed(error) => {
                        JobEventKind::Failed { error }
                    }
                };
                events.push(JobEvent {
                    index: emitted as u64,
                    timestamp: Timestamp::now(),
                    kind,
                });
                let output = CliOutput::facet(events).with_provenance(subscription.provenance());
                crate::shell_stream::emit_events(&output, executor.cancellation())?;
                return Ok(output);
            }
            if !events.is_empty()
                && crate::shell_stream::emit_events(
                    &CliOutput::facet(events.clone()).with_provenance(subscription.provenance()),
                    executor.cancellation(),
                )?
            {
                events.clear();
            }
            tokio::time::sleep(EVENT_POLL_INTERVAL).await;
        }
    }
}

cloud_terrastodon_registry::register_thing!(JobWatchCommand);
cloud_terrastodon_registry::register_agent_command!(
    JobWatchCommand,
    ask_by_default: false,
    effects = [Read],
    streams_rows = true,
    page_eligible = false,
);

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ShellVariables;
    use cloud_terrastodon_cache::WorkCache;
    use cloud_terrastodon_execution::AnonymousAuthenticationProvider;
    use eyre::eyre;
    use facet_value::Value;
    use std::sync::Arc;
    use teamy_cancellation::CancellationToken;

    #[tokio::test]
    async fn watch_returns_items_progress_and_one_terminal_event() -> Result<()> {
        let (writer, history) =
            cloud_terrastodon_execution::StreamHistory::<Value>::open(CancellationToken::new());
        writer.append(vec![Value::from(1_u32), Value::from(2_u32)])?;
        writer.progress(2, 8);
        writer.finish(cloud_terrastodon_execution::StreamEnd::Completed);
        let stream = crate::shell_stream::ShellStream::fixture(
            cloud_terrastodon_execution::CallerPrincipal::Human,
            history,
            None,
        );

        let token = CancellationToken::new();
        let events = token
            .with_async_scope(async |scope| {
                let executor = CloudTerrastodonExecutor::new(
                    WorkCache::temporary()?,
                    Arc::new(AnonymousAuthenticationProvider),
                    scope.clone(),
                );
                let variables = ShellVariables::default();
                variables
                    .streams
                    .lock()
                    .map_err(|_| eyre!("lock"))?
                    .push(Arc::downgrade(&stream));
                format!("job watch {} --after=1", stream.job)
                    .parse::<crate::CloudTerrastodonShellExpression>()?
                    .prepare_notebook_with_variables(&executor, Some(&variables), false)
                    .await?
                    .invoke_with_variables(&executor, &variables)
                    .await
            })
            .await?;
        let events = events
            .peek_facet()
            .expect("events")
            .get::<Vec<JobEvent>>()?;
        assert!(matches!(
            &events[0].kind,
            JobEventKind::Item { index } if *index == 1
        ));
        assert!(matches!(
            &events[1].kind,
            JobEventKind::Progress { items, bytes } if (*items, *bytes) == (2, 8)
        ));
        assert!(matches!(&events[2].kind, JobEventKind::Completed));
        Ok(())
    }
}
