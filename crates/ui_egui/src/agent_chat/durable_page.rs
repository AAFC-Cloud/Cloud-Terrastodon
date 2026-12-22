use super::agent_chat_state::AgentChat;
use crate::portal_tab_open::PortalTabOpen;
use cloud_terrastodon_shell::AgentApprovalStore;
use teamy_cancellation::CancellationScope;

/// Dependencies of the standalone resource. The window handles navigation and
/// scheduling after the frame, including when the review changes the active tab.
pub(super) struct DurablePage<'a> {
    pub tab: crate::portal_tab_id::PortalTabId,
    pub demo_mode: bool,
    pub mods: Option<&'a mut crate::mod_manager::ModManager>,
    pub agent_chat: &'a mut AgentChat,
    pub rules: &'a AgentApprovalStore,
    pub scope: &'a CancellationScope,
    pub navigation: Option<PortalTabOpen>,
}
