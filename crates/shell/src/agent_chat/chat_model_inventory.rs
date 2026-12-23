use super::ChatModelEntry;

/// Aggregated CTMP model-backend discovery result keeping partial provider errors isolated.
#[derive(Debug, Default)]
pub struct ChatModelInventory {
    pub models: Vec<ChatModelEntry>,
    pub failures: Vec<(String, eyre::Report)>,
}
