/// Estimate text tokens for display without loading a tokenizer or counting
/// image data and chat-template overhead.
pub(super) fn estimate_text_tokens(text: &str) -> u64 {
    (text.len() as u64).div_ceil(4)
}
