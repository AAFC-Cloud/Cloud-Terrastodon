use crate::WindowEvent;
use crate::agent_window::request_events;
use cloud_terrastodon_app::CliOutput;
use eyre::Result;
use facet::Facet;
use facet::Shape;
use teamy_cancellation::CancellationScope;

/// Wait for changes to one open window and return the next actual events.
///
/// `--after` is the last sequence you observed. The command returns when at
/// least one later event exists instead of repeating the current tab state.
#[derive(Debug, Facet)]
pub struct AgentWindowEventWatchArgs {
    /// Window process ID from `agent window list`.
    #[facet(figue::positional)]
    pub window_id: u32,
    /// Exclude this sequence and all earlier events.
    #[facet(figue::named, default)]
    pub after: u64,
}

impl AgentWindowEventWatchArgs {
    pub(crate) async fn invoke(self, scope: &CancellationScope) -> Result<CliOutput> {
        let window_id = self.window_id;
        let mut after = self.after;
        loop {
            let events = crate::event_watch::wait_for_change(scope, || async move {
                let events = request_events(Some(window_id), after).await?;
                Ok((!events.is_empty()).then_some(events))
            })
            .await?;
            if let Some(last) = events.last() {
                after = last.sequence;
            }
            let output = CliOutput::facet(events);
            if !crate::shell_stream::emit_events(&output, scope)? {
                return Ok(output);
            }
        }
    }

    pub(crate) fn static_source_shape(&self) -> &'static Shape {
        Vec::<WindowEvent>::SHAPE
    }
}

cloud_terrastodon_registry::register_thing!(AgentWindowEventWatchArgs);
cloud_terrastodon_registry::register_agent_command!(
    AgentWindowEventWatchArgs,
    ask_by_default: false,
    effects = [Read],
    streams_rows = true,
    page_eligible = false,
);
crate::register_shell_command_context!(
    AgentWindowEventWatchArgs,
    crate::ShellCommandContextRequirement::new::<AgentWindowEventWatchArgs>()
        .with_required_contexts(&[crate::ShellContextKind::InteractiveTerminal]),
);
