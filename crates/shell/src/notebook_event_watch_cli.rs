use crate::NotebookEvent;
use crate::NotebookId;
use crate::NotebookRevision;
use crate::NotebookStore;
use crate::ShellCommandContextRequirement;
use crate::ShellContextKind;
use cloud_terrastodon_app::CliOutput;
use cloud_terrastodon_execution::CloudTerrastodonExecutor;
use eyre::Result;
use facet::Facet;
use facet::Shape;

/// Wait for Notebook events after a revision and return the next actual changes.
///
/// With no `--after`, the watch replays the retained events visible to the caller. Pass the
/// last revision you observed to wait for later events. The command returns when
/// at least one new event exists, so callers advance their cursor instead of
/// receiving the same state repeatedly.
#[derive(Debug, Clone, Facet)]
pub struct NotebookEventWatchArgs {
    /// Notebook to address.
    #[facet(figue::positional)]
    pub notebook: NotebookId,
    /// Exclude this revision and all earlier events.
    #[facet(figue::named, default)]
    pub after: Option<NotebookRevision>,
}

impl NotebookEventWatchArgs {
    pub(crate) async fn invoke(
        self,
        store: &NotebookStore,
        executor: &CloudTerrastodonExecutor,
    ) -> Result<CliOutput> {
        let mut after = self.after;
        loop {
            let events = store
                .watch_events_for_origin(
                    self.notebook,
                    after,
                    executor.origin(),
                    executor.cancellation(),
                )
                .await?;
            after = events.last().map(|event| event.revision);
            let output = CliOutput::facet(events);
            if !crate::shell_stream::emit_events(&output, executor.cancellation())? {
                return Ok(output);
            }
        }
    }

    pub(crate) fn static_source_shape(&self) -> &'static Shape {
        Vec::<NotebookEvent>::SHAPE
    }
}

cloud_terrastodon_registry::register_thing!(NotebookEventWatchArgs);
cloud_terrastodon_registry::register_agent_command!(
    NotebookEventWatchArgs,
    ask_by_default: false,
    effects = [Read],
    streams_rows = true,
    page_eligible = false,
);
crate::register_shell_command_context!(
    NotebookEventWatchArgs,
    ShellCommandContextRequirement::new::<NotebookEventWatchArgs>().with_required_contexts(&[
        ShellContextKind::ShellWorkspace,
        ShellContextKind::AgentChatThread,
    ]),
);
