use facet::Facet;
#[derive(Debug, Clone, Facet)]
pub struct ChatLimits {
    pub context_tokens: Option<u64>,
    pub share_tokens: u64,
}
impl Default for ChatLimits {
    fn default() -> Self {
        Self {
            context_tokens: None,
            share_tokens: 4096,
        }
    }
}
