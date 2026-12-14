use crate::agent_chat::ChatCallId;
use cloud_terrastodon_app::CliOutput;
use std::collections::{BTreeMap, HashMap};

/// A restarted host may only have a suffix of a chat's numbered results.
#[derive(Default)]
pub(crate) struct SavedToolOutputs {
    pub values: BTreeMap<usize, CliOutput>,
    pub calls: HashMap<ChatCallId, usize>,
}
