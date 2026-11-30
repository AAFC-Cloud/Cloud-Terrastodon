use cloud_terrastodon_user_input::TerminalTextExt;
use std::borrow::Cow;

pub(crate) fn terminal_text(text: &str) -> Cow<'_, str> {
    if text
        .chars()
        .all(|character| character == '\n' || !character.is_control())
    {
        return Cow::Borrowed(text);
    }
    Cow::Owned(
        text.split('\n')
            .map(TerminalTextExt::sanitized_for_terminal)
            .collect::<Vec<_>>()
            .join("\n"),
    )
}
