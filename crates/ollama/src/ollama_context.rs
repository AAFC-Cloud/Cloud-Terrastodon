use cloud_terrastodon_ollama_types::OllamaMessage;
use cloud_terrastodon_ollama_types::OllamaMessageRole;
use eyre::Result;
use eyre::ensure;
use eyre::eyre;
use std::collections::BTreeMap;
use std::ops::Range;
use std::sync::Mutex;

/// Model-visible text for completed exchanges. Never copy images, hidden
/// thinking, system instructions or unshared tool output into shell commands.
#[derive(Default)]
pub struct OllamaContext {
    state: Mutex<ContextState>,
}

#[derive(Default)]
struct ContextState {
    next: u64,
    ids: Vec<u64>,
    invalid: std::collections::BTreeSet<u64>,
    entries: BTreeMap<u64, (Range<usize>, String, bool)>,
    removals: Vec<Range<usize>>,
    notes: Vec<String>,
}

impl OllamaContext {
    fn lock(&self) -> Result<std::sync::MutexGuard<'_, ContextState>> {
        self.state
            .lock()
            .map_err(|_| eyre!("chat context unavailable"))
    }

    pub(crate) fn begin(&self, history: &[OllamaMessage], pending: &[OllamaMessage]) -> Result<()> {
        let mut state = self.lock()?;
        state.entries.clear();
        state.removals.clear();
        state.notes.clear();
        let messages = history.iter().chain(pending).collect::<Vec<_>>();
        // A cancelled turn may have discarded the last uncommitted message.
        state.ids.truncate(messages.len());
        while state.ids.len() < messages.len() {
            let id = state.next;
            state.next += 1;
            state.ids.push(id);
        }
        let mut start = 0;
        while start < messages.len() {
            let msg = messages[start];
            let end = start + 1 + msg.tool_calls.len();
            ensure!(
                end <= messages.len()
                    && messages[start + 1..end]
                        .iter()
                        .all(|m| m.role == OllamaMessageRole::Tool),
                "incomplete tool exchange"
            );
            let removable = msg.role == OllamaMessageRole::Assistant
                && (!msg.tool_calls.is_empty() || msg.content.starts_with("[Working note] "));
            let mut body = format!("{:?} {}", msg.role, msg.content);
            for (call, reply) in msg.tool_calls.iter().zip(&messages[start + 1..end]) {
                body.push_str(&format!(
                    " {} {}\n{}",
                    call.function.name,
                    facet_json::to_string(&call.function.arguments)?,
                    reply.content
                ));
            }
            let id = state.ids[start];
            if state.invalid.contains(&id) {
                body.insert_str(0, "[failed preparation] ");
            }
            state.entries.insert(id, (start..end, body, removable));
            start = end;
        }
        Ok(())
    }

    pub fn list(&self) -> Result<Vec<String>> {
        Ok(self
            .lock()?
            .entries
            .iter()
            .map(|(id, (_, text, editable))| {
                let label = if *editable { "editable" } else { "protected" };
                format!(
                    "{id} {label} {}",
                    text.chars().take(160).collect::<String>()
                )
            })
            .collect())
    }

    pub fn show(&self, id: u64) -> Result<String> {
        self.lock()?
            .entries
            .get(&id)
            .map(|entry| entry.1.clone())
            .ok_or_else(|| eyre!("unknown context ID {id}"))
    }

    pub fn remove(&self, id: u64) -> Result<String> {
        let mut state = self.lock()?;
        let (range, _, editable) = state
            .entries
            .get(&id)
            .ok_or_else(|| eyre!("unknown context ID {id}"))?;
        ensure!(*editable, "context ID {id} is protected");
        let range = range.clone();
        ensure!(
            !state.removals.contains(&range),
            "already scheduled for removal"
        );
        state.removals.push(range);
        Ok(format!("Removing exchange {id} before the next request"))
    }

    pub fn add(&self, note: String) -> Result<String> {
        ensure!(
            !note.trim().is_empty() && note.len() <= 4096,
            "use a nonempty note of at most 4096 bytes"
        );
        self.lock()?.notes.push(note);
        Ok("Adding working note before the next request".into())
    }

    pub(crate) fn apply(
        &self,
        history: &mut Vec<OllamaMessage>,
        pending: &mut Vec<OllamaMessage>,
        outcome: crate::OllamaToolOutcome,
    ) -> Result<()> {
        let mut state = self.lock()?;
        ensure!(
            state.ids.len() == history.len() + pending.len(),
            "stale context edit"
        );
        let split = history.len();
        ensure!(
            state
                .removals
                .iter()
                .all(|r| r.end <= split || r.start >= split),
            "invalid context boundary"
        );
        state
            .removals
            .sort_by_key(|range| std::cmp::Reverse(range.start));
        for range in std::mem::take(&mut state.removals) {
            let id = state.ids[range.start];
            state.invalid.remove(&id);
            state.ids.drain(range.clone());
            if range.start >= split {
                pending.drain(range.start - split..range.end - split);
            } else {
                history.drain(range);
            }
        }
        for note in state.notes.drain(..) {
            pending.push(OllamaMessage::new(
                OllamaMessageRole::Assistant,
                format!("[Working note] {note}"),
            ));
        }
        // The assistant call follows all newly inserted notes. Mark
        // preparation failures for the model, without guessing retries.
        if outcome == crate::OllamaToolOutcome::Invalid {
            let batch = state.next + (history.len() + pending.len() - state.ids.len()) as u64;
            state.invalid.insert(batch);
        }
        state.entries.clear();
        Ok(())
    }
}
