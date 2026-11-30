use ratatui_textarea::CursorMove;
use ratatui_textarea::TextArea;

/// Submitted prompts and the draft to restore when leaving history recall.
#[derive(Default)]
pub(crate) struct OllamaPromptHistory {
    prompts: Vec<String>,
    recall: Option<(usize, TextArea<'static>)>,
}

impl OllamaPromptHistory {
    pub(crate) fn remember(&mut self, prompt: &str) {
        if !prompt.trim().is_empty() {
            self.prompts.push(prompt.to_owned());
        }
    }

    pub(crate) fn stop_recalling(&mut self) {
        self.recall = None;
    }

    pub(crate) fn previous(&mut self, draft: &mut TextArea<'static>) {
        let index = match &mut self.recall {
            Some((0, _)) => return,
            Some((index, _)) => {
                *index -= 1;
                *index
            }
            None => {
                let Some(index) = self.prompts.len().checked_sub(1) else {
                    return;
                };
                self.recall = Some((index, std::mem::take(draft)));
                index
            }
        };
        *draft = recalled_prompt(&self.prompts[index]);
    }

    pub(crate) fn next(&mut self, draft: &mut TextArea<'static>) {
        let Some((index, _)) = &mut self.recall else {
            return;
        };
        *index += 1;
        if let Some(prompt) = self.prompts.get(*index) {
            *draft = recalled_prompt(prompt);
        } else if let Some((_, original)) = self.recall.take() {
            *draft = original;
        }
    }
}

fn recalled_prompt(prompt: &str) -> TextArea<'static> {
    let mut draft = TextArea::from(prompt.split('\n'));
    draft.move_cursor(CursorMove::Bottom);
    draft.move_cursor(CursorMove::End);
    draft
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn recalls_submitted_prompts_and_restores_the_unfinished_draft() {
        let mut history = OllamaPromptHistory::default();
        history.remember("first\nsecond\n");
        history.remember("latest");
        let mut draft = TextArea::from(["unfinished draft"]);
        draft.move_cursor(CursorMove::Jump(0, 3));

        history.previous(&mut draft);
        assert_eq!(draft.lines(), ["latest"]);
        assert_eq!(draft.cursor(), (0, 6));
        history.previous(&mut draft);
        assert_eq!(draft.lines(), ["first", "second", ""]);
        assert_eq!(draft.cursor(), (2, 0));

        history.next(&mut draft);
        assert_eq!(draft.lines(), ["latest"]);
        history.next(&mut draft);
        assert_eq!(draft.lines(), ["unfinished draft"]);
        assert_eq!(draft.cursor(), (0, 3));
    }
}
