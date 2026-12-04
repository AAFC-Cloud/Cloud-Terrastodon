/// What information about tool results to include in a copied conversation.
#[derive(Clone, Copy)]
pub(super) enum AgentChatTranscriptMode {
    Summaries,
    Shapes,
    Results,
}
