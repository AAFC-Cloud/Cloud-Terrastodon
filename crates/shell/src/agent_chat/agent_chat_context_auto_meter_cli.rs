use super::MeterEnabled;
use crate::AgentChatThreadId;
use facet::Facet;
#[derive(Debug, Facet)]
pub struct AgentChatContextAutoMeterArgs {
    #[facet(figue::positional)]
    pub chat_id: AgentChatThreadId,
    /// Supply true or false.
    #[facet(figue::named)]
    pub enabled: MeterEnabled,
    #[facet(figue::named)]
    pub threshold_percent: Option<u8>,
}
cloud_terrastodon_registry::register_thing!(AgentChatContextAutoMeterArgs);
cloud_terrastodon_registry::register_agent_command!(AgentChatContextAutoMeterArgs,ask_by_default:true,effects=[Write]);
use super::super::ChatChange;
use crate::AgentApprovalStore;
use cloud_terrastodon_app::CliOutput;
use cloud_terrastodon_execution::ExecutionOrigin;
use eyre::Result;
impl AgentChatContextAutoMeterArgs {
    pub(crate) fn invoke(
        self,
        rules: &AgentApprovalStore,
        origin: ExecutionOrigin,
    ) -> Result<CliOutput> {
        let store = rules.chats();
        let chat = store.snapshot(self.chat_id)?;
        let mut limits = chat.limits;
        limits.auto_meter = matches!(self.enabled, MeterEnabled::True);
        limits.threshold_percent = self.threshold_percent.or(limits.threshold_percent);
        Ok(CliOutput::facet(
            store
                .append(
                    self.chat_id,
                    Some(chat.status.revision),
                    origin,
                    ChatChange::Limits(limits),
                )?
                .limits,
        ))
    }
}
