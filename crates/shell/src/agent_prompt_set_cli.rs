use crate::AgentPromptShowArgs;
use crate::AgentPromptStore;
use cloud_terrastodon_app::CliOutput;
use eyre::Result;
use facet::Facet;
use facet::Shape;
use teamy_cancellation::CancellationScope;

/// Save the system prompt template for future Agent Chat threads.
#[derive(Debug, Facet)]
pub struct AgentPromptSetArgs {
    /// The full prompt template. Quote text containing spaces or line breaks.
    #[facet(figue::positional)]
    pub prompt: String,
}

impl AgentPromptSetArgs {
    pub(crate) fn invoke(
        self,
        _scope: &CancellationScope,
        store: &AgentPromptStore,
    ) -> Result<CliOutput> {
        store.save(&self.prompt)?;
        Ok(AgentPromptShowArgs::output(self.prompt))
    }

    pub(crate) fn static_source_shape(&self) -> &'static Shape {
        String::SHAPE
    }
}

cloud_terrastodon_registry::register_agent_command!(AgentPromptSetArgs, ask_by_default: true, effects = [Write]);
