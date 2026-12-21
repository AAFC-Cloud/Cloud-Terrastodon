use crate::chat_view::ChatView;
use crate::portal_tab_target::PortalTabTarget;
use cloud_terrastodon_shell::AgentChatThreadId;
use cloud_terrastodon_shell::CommandProfileId;
use cloud_terrastodon_shell::agent_chat::ChatStatus;
use facet::Facet;
use jiff::Timestamp;

/// The current revision of a conversation in the Shell inventory.
#[derive(Facet)]
pub(super) struct ChatRow {
    pub id: AgentChatThreadId,
    pub title: String,
    pub updated_at: Timestamp,
    pub created_at: Timestamp,
    pub revision: u64,
    pub profile: String,
    pub model: String,
    pub state: String,
    pub pending: usize,
    pub target: PortalTabTarget,
}

impl ChatRow {
    pub fn new(status: &ChatStatus, active: Option<&CommandProfileId>) -> Self {
        Self {
            id: status.chat_id,
            title: status.title.clone(),
            created_at: status.created_at,
            updated_at: status.updated_at,
            revision: status.revision,
            profile: if status.profile.follows_active() {
                active.map_or_else(
                    || "Follow default".into(),
                    |current| format!("Follow default · {current}"),
                )
            } else {
                status.profile.to_string()
            },
            model: status.model.to_string(),
            state: if status.paused {
                "Paused".into()
            } else {
                status.state.label().to_string()
            },
            pending: status.pending,
            target: PortalTabTarget::Chat {
                id: status.chat_id,
                view: ChatView::Conversation,
            },
        }
    }
}
