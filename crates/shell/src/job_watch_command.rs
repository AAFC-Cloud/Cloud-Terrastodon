use crate::JobEvent;
use crate::JobEventKind;
use crate::ShellVariables;
use crate::event_watch::EVENT_POLL_INTERVAL;
use cloud_terrastodon_app::CliOutput;
use cloud_terrastodon_execution::CloudTerrastodonExecutor;
use eyre::Result;
use eyre::ensure;
use eyre::eyre;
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
        self,
        variables: &ShellVariables,
        executor: &CloudTerrastodonExecutor,
    ) -> Result<CliOutput> {
        let history = {
            let streams = variables
                .streams
                .lock()
                .map_err(|_| eyre!("stream index unavailable"))?;
            streams
                .iter()
                .filter_map(|entry| entry.upgrade())
                .find(|stream| {
                    stream.job.to_string() == self.id || stream.history.id().to_string() == self.id
                })
                .map(|stream| stream.history.clone())
                .ok_or_else(|| eyre!("no matching entry in this session"))?
        };
        let after = usize::try_from(self.after)?;
        ensure!(
            after <= history.len(),
            "unknown job offset {after}; the job has {} items",
            history.len()
        );
        let mut emitted = after;
        let mut progress = None;
        let mut events = Vec::new();
        loop {
            executor.cancellation().bail_if_cancelled()?;
            for batch in history.batches() {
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
            let current_progress = history.progress();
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
            if let Some(end) = history.end() {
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
                let output = CliOutput::facet(events);
                crate::shell_stream::emit_events(&output, executor.cancellation())?;
                return Ok(output);
            }
            if !events.is_empty()
                && crate::shell_stream::emit_events(
                    &CliOutput::facet(events.clone()),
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
);

#[cfg(test)]
mod tests {
    use super::*;
    use cloud_terrastodon_cache::WorkCache;
    use cloud_terrastodon_execution::AnonymousAuthenticationProvider;
    use facet_value::Value;
    use std::sync::Arc;
    use std::sync::OnceLock;
    use std::time::Instant;
    use teamy_cancellation::CancellationToken;

    #[tokio::test]
    async fn watch_returns_items_progress_and_one_terminal_event() -> Result<()> {
        let (writer, history) =
            cloud_terrastodon_execution::StreamHistory::<Value>::open(CancellationToken::new());
        writer.append(vec![Value::from(1_u32), Value::from(2_u32)])?;
        writer.progress(2, 8);
        writer.finish(cloud_terrastodon_execution::StreamEnd::Completed);
        let job = uuid::Uuid::new_v4();
        let stream = Arc::new(crate::shell_stream::ShellStream {
            handle_id: Default::default(),
            owner: cloud_terrastodon_execution::CallerPrincipal::Human,
            revoked: Default::default(),
            provider: Default::default(),
            run_id: None,
            job,
            history,
            shape: None,
            command: "fixture".to_owned(),
            started: Instant::now(),
            lineage: Default::default(),
            scalar: OnceLock::new(),
        });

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
                JobWatchCommand {
                    id: job.to_string(),
                    after: 1,
                }
                .invoke(&variables, &executor)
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
