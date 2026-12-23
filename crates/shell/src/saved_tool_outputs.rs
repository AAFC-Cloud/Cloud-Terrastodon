use crate::agent_chat::ChatCallId;
use cloud_terrastodon_app::CliOutput;
use std::collections::BTreeMap;
use std::collections::HashMap;
use uuid::Uuid;

/// A restarted host may only have a suffix of a chat's numbered results.
#[derive(Default)]
pub(crate) struct SavedToolOutputs {
    pub values: BTreeMap<usize, CliOutput>,
    pub calls: HashMap<ChatCallId, usize>,
    /// The single paused attempt in this chat. A receiver can be hidden or
    /// non-serializable, and cannot be reconstructed from its presentation.
    pub receiver: Option<(Uuid, CliOutput)>,
}
