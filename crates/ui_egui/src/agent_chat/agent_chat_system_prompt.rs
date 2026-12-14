use cloud_terrastodon_shell::AgentChatThreadId;

pub(super) fn render(base: &str, thread_id: AgentChatThreadId) -> String {
    let mut prompt = base.replace("{thread_id}", &thread_id.to_string());
    if !prompt.is_empty() {
        prompt.push_str("\n\n");
    }
    prompt.push_str(&format!("Your thread ID is {thread_id}."));
    prompt
}
