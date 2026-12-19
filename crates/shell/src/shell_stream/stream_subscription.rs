use super::ShellStream;
use super::StreamCardinality;
use crate::shell_stream_handle::ShellStreamHandle;
use cloud_terrastodon_app::CliOutput;
use cloud_terrastodon_execution::CloudTerrastodonExecutor;
use cloud_terrastodon_execution::LiveHandle;
use cloud_terrastodon_execution::LiveHandleRegistry;
use cloud_terrastodon_execution::OperationAuthorizationDecisionRequest;
use cloud_terrastodon_execution::ResourceCapabilityRight::Read;
use cloud_terrastodon_execution::ResourceCapabilityRight::Subscribe;
use cloud_terrastodon_execution::StreamBatch;
use cloud_terrastodon_execution::StreamEnd;
use cloud_terrastodon_execution::ValueProvenance;
use eyre::Result;
use eyre::ensure;
use eyre::eyre;
use facet_value::Value;
use futures::StreamExt;
use futures::stream;
use futures::stream::BoxStream;
use std::sync::Arc;
use std::sync::atomic::Ordering;

/// Admission to one consumer of one history. A handle or an authorization
/// preview cannot construct this capability. The cursor owner consumes it.
pub(crate) struct StreamSubscription {
    #[cfg(test)]
    reader: cloud_terrastodon_execution::CallerPrincipal,
    source: Arc<ShellStream>,
    leases: Arc<LiveHandleRegistry>,
    generation: u64,
    lineage: ValueProvenance,
}

impl StreamSubscription {
    pub(crate) async fn admit(
        source: &Arc<ShellStream>,
        executor: &CloudTerrastodonExecutor,
        request: &OperationAuthorizationDecisionRequest,
    ) -> Result<Self> {
        let generation = source.descriptor().generation;
        source
            .admit_access(executor, request, vec![Read, Subscribe])
            .await?;
        let lineage = request
            .pipeline_input
            .as_ref()
            .map(|p| p.provenance.clone())
            .unwrap_or_default();
        Ok(Self {
            #[cfg(test)]
            reader: executor.caller().clone(),
            source: source.clone(),
            leases: executor.live_handles().clone(),
            generation,
            lineage,
        })
    }

    pub(crate) fn check_lease(&self) -> Result<()> {
        ensure!(
            !self.source.revoked.load(Ordering::Acquire)
                && self
                    .leases
                    .is_valid_lease(self.source.handle_id, self.generation),
            "Stream revoked"
        );
        Ok(())
    }

    fn begin_read(&self) -> Result<()> {
        self.check_lease()?;
        #[cfg(test)]
        self.source
            .cursors
            .lock()
            .unwrap()
            .push(self.reader.clone());
        Ok(())
    }

    /// A direct count does not need to retain or replay any rows. Wait for the
    /// terminal outcome before trusting the length or the producer's lineage.
    pub(crate) async fn count_input(
        &self,
        executor: &CloudTerrastodonExecutor,
    ) -> Result<CliOutput> {
        self.begin_read()?;
        let mut cursor = self.source.history.new_items();
        loop {
            tokio::select! {
                biased;
                _ = executor.cancellation().cancelled() => {
                    return Err(eyre!("subscription cancelled"));
                }
                item = cursor.next() => {
                    self.check_lease()?;
                    if item.is_none() {
                        break;
                    }
                }
            }
        }
        if let Some(StreamEnd::Failed(reason)) = self.end() {
            return Err(eyre!("upstream job failed: {reason}"));
        }
        let rows = match self.scalar() {
            Some(scalar) => scalar.clone_value(),
            None => CliOutput::facet(StreamCardinality(self.item_count()))
                .with_source_receipt(&self.as_input())?,
        };
        Ok(rows.with_provenance(self.provenance()))
    }

    // Keep the Arc and cursor private. Both expose control of the producer,
    // which a read and subscribe grant does not convey.
    pub(crate) fn replay_and_tail(
        &self,
        require_complete: bool,
    ) -> Result<BoxStream<'_, Result<Option<Value>>>> {
        self.begin_read()?;
        let history = &self.source.history;
        if require_complete {
            ensure!(
                history
                    .batches()
                    .first()
                    .is_none_or(|batch| batch.first == 0),
                "Stream history has already evicted rows. Use snapshot for retained rows or new for future rows"
            );
        }
        let (past, cursor) = history.replay_and_tail();
        let tail = stream::try_unfold(
            (cursor, past.len()),
            move |(mut cursor, received)| async move {
                match cursor.next().await {
                    Some(value) => Ok(Some((Some(value.as_ref().clone()), (cursor, received + 1)))),
                    None => {
                        if let Some(StreamEnd::Failed(reason)) = cursor.history().end() {
                            return Err(eyre!("upstream job failed: {reason}"));
                        }
                        ensure!(
                            !require_complete || received == cursor.history().len(),
                            "Stream reader fell behind and lost rows before completion"
                        );
                        Ok(None)
                    }
                }
            },
        );
        // The sentinel separates the retained prefix from newly arriving rows.
        Ok(stream::iter(
            past.into_iter()
                .map(|v| Ok(Some(v.as_ref().clone())))
                .chain([Ok(None)]),
        )
        .chain(tail)
        .map(|row| self.check_lease().and(row))
        .boxed())
    }

    pub(crate) fn snapshot(&self) -> Vec<Arc<Value>> {
        self.source.history.snapshot()
    }

    pub(crate) fn item_count(&self) -> usize {
        self.source.history.len()
    }

    pub(crate) fn batches(&self) -> Vec<Arc<StreamBatch<Value>>> {
        self.source.history.batches()
    }

    pub(crate) fn progress(&self) -> Option<(u64, u64)> {
        self.source.history.progress()
    }

    pub(crate) fn end(&self) -> Option<StreamEnd> {
        self.source.history.end()
    }

    pub(crate) fn restrict(&mut self, lineage: &ValueProvenance) {
        self.lineage = self.lineage.join(lineage);
    }

    pub(crate) fn provenance(&self) -> ValueProvenance {
        self.source.provenance().join(&self.lineage)
    }

    pub(crate) fn scalar(&self) -> Option<&CliOutput> {
        self.source.scalar.get()
    }

    pub(crate) fn as_input(&self) -> CliOutput {
        ShellStreamHandle(self.source.clone())
            .into_output()
            .with_provenance(self.provenance())
    }
}
