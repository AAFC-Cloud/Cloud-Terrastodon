/// What information about tool results to include in a copied conversation.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum AgentChatTranscriptMode {
    ModelSent,
    Summaries,
    Shapes,
    Results,
}
