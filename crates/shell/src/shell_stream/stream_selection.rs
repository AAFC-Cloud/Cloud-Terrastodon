use super::ShellStream;
use super::StreamSubscription;
use crate::ShellVariables;
use crate::job_query::JobQuery;
use crate::job_watch_command::JobWatchCommand;
use cloud_terrastodon_app::CliOutput;
use cloud_terrastodon_execution::CloudTerrastodonExecutor;
use cloud_terrastodon_execution::LiveHandle;
use cloud_terrastodon_execution::ResourceCapabilityRight::Control;
use cloud_terrastodon_execution::ResourceCapabilityRight::Read;
use cloud_terrastodon_execution::ResourceCapabilityRight::Subscribe;
use cloud_terrastodon_execution::ResourceDescriptor;
use cloud_terrastodon_execution::ValueProvenance;
use eyre::Result;
use eyre::ensure;
use eyre::eyre;
use std::sync::Arc;

/// Capture the exact targets once. A stream published during review cannot be
/// smuggled into a previously authorized inventory by repeating the lookup.
pub(crate) enum StreamSelection<'a> {
    List(Vec<Arc<ShellStream>>),
    Show(Arc<ShellStream>),
    Watch(Arc<ShellStream>, &'a JobWatchCommand),
    Pause(Arc<ShellStream>),
    Resume(Arc<ShellStream>),
}

impl<'a> JobQuery<'a> {
    pub(crate) fn resolve(self, variables: Option<&ShellVariables>) -> Result<StreamSelection<'a>> {
        let workspace = variables.ok_or_else(|| eyre!("Stream inspection requires a workspace"))?;
        let index = workspace
            .streams
            .lock()
            .map_err(|_| eyre!("stream index unavailable"))?;
        let mut entries = index.iter().filter_map(|w| w.upgrade());
        let missing = || eyre!("no matching entry in this session");
        Ok(match self {
            Self::List => StreamSelection::List(entries.collect()),
            Self::Job { id } => StreamSelection::Show(
                entries
                    .find(|s| s.job.to_string() == id)
                    .ok_or_else(missing)?,
            ),
            Self::Watch(args) => StreamSelection::Watch(
                entries
                    .find(|s| s.job.to_string() == args.id || s.history.id().to_string() == args.id)
                    .ok_or_else(missing)?,
                args,
            ),
            Self::Stream { id } | Self::Pause { id } | Self::Resume { id } => {
                let stream = entries
                    .find(|s| s.history.id().to_string() == id)
                    .ok_or_else(missing)?;
                match self {
                    Self::Pause { .. } => StreamSelection::Pause(stream),
                    Self::Resume { .. } => StreamSelection::Resume(stream),
                    _ => StreamSelection::Show(stream),
                }
            }
        })
    }
}

impl StreamSelection<'_> {
    fn targets(&self) -> &[Arc<ShellStream>] {
        match self {
            Self::List(streams) => streams,
            Self::Show(s) | Self::Watch(s, _) | Self::Pause(s) | Self::Resume(s) => {
                std::slice::from_ref(s)
            }
        }
    }

    pub(crate) fn resources(
        &self,
        executor: &CloudTerrastodonExecutor,
    ) -> Result<Vec<ResourceDescriptor>> {
        self.targets()
            .iter()
            .map(|stream| {
                let mut resource = executor
                    .live_handles()
                    .register(&(stream.clone() as Arc<dyn LiveHandle>));
                resource.required_rights = match self {
                    Self::List(_) | Self::Show(_) => vec![Read],
                    Self::Watch(..) => vec![Read, Subscribe],
                    Self::Pause(_) | Self::Resume(_) => {
                        ensure!(
                            stream.owner == *executor.caller(),
                            "Only the producer can control this stream"
                        );
                        vec![Read, Control]
                    }
                };
                Ok(resource)
            })
            .collect()
    }

    pub(crate) async fn invoke(self, executor: &CloudTerrastodonExecutor) -> Result<CliOutput> {
        let mut request = executor
            .stage_request()
            .ok_or_else(|| eyre!("Missing stream query authorization request"))?
            .clone();
        // Replace the proposed targets. The workspace may have changed since preparation.
        request.resources = self.resources(executor)?;
        if let Self::Watch(stream, args) = self {
            let subscription = StreamSubscription::admit(&stream, executor, &request).await?;
            return args.invoke(subscription, executor).await;
        }
        executor.evaluate_authorization_request(&request).await?;
        let mut lineage = ValueProvenance::new();
        for stream in self.targets() {
            ensure!(
                executor.live_handles().is_valid_lease(stream.handle_id, 0),
                "Stream revoked during review"
            );
            lineage = lineage.join(&stream.provenance());
        }
        if let Self::Pause(stream) | Self::Resume(stream) = &self {
            stream.provider.pause(matches!(self, Self::Pause(_)))?;
        }
        let result = match self {
            Self::List(streams) => {
                CliOutput::facet(streams.iter().map(|s| s.summary()).collect::<Vec<_>>())
            }
            Self::Show(s) | Self::Pause(s) | Self::Resume(s) | Self::Watch(s, _) => {
                CliOutput::facet(s.summary())
            }
        };
        Ok(result.with_provenance(lineage))
    }
}
