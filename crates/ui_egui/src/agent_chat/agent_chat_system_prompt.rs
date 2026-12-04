use cloud_terrastodon_shell::AgentChatThreadId;

pub(super) fn render(base: &str, thread_id: AgentChatThreadId, suggest_title: bool) -> String {
    let mut prompt = base.replace("{thread_id}", &thread_id.to_string());
    if !prompt.is_empty() {
        prompt.push_str("\n\n");
    }
    prompt.push_str(&format!("Your thread ID is {thread_id}."));
    if suggest_title {
        prompt.push_str(&format!(
            r#"

Before answering or using other tools on the first turn, set a short chat title that summarizes the user's first message. Call shell_execute with the command agent thread rename {thread_id} "Short descriptive title". Replace the example title with your own and keep it quoted. Try once, then continue with the user's request even if the rename is unavailable or denied."#
        ));
    }
    prompt
}
