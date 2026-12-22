use crate::ShellPipelineShape;
use crate::ShellShapeType;
use crate::agent_chat::ChatCallId;
use crate::saved_tool_outputs::SavedToolOutputs;
use crate::shell_tool_result_info::ShellToolResultInfo;
use cloud_terrastodon_app::CliOutput;
use eyre::Result;
use eyre::ensure;
use eyre::eyre;
use std::sync::Arc;
use std::sync::Mutex;
use std::sync::MutexGuard;
use uuid::Uuid;

/// The command results saved by one conversation. A result's index stays stable
/// for the life of the conversation, including when sharing with the model is denied.
#[derive(Clone, Default)]
pub struct ShellToolResults {
    /// Private to this live chat. No notebook or other thread receives these handles.
    pub(crate) variables: Arc<tokio::sync::Mutex<crate::ShellVariables>>,
    outputs: Arc<Mutex<SavedToolOutputs>>,
    previews: Arc<Mutex<std::collections::HashMap<ChatCallId, String>>>,
}

impl ShellToolResults {
    pub(crate) fn pause_receiver(&self, attempt: Uuid, value: &CliOutput) -> Result<()> {
        self.outputs()?.receiver = Some((attempt, value.clone_value()));
        Ok(())
    }

    pub(crate) fn paused_receiver(&self, attempt: Uuid) -> Result<CliOutput> {
        self.outputs()?
            .receiver
            .as_ref()
            .filter(|(id, _)| *id == attempt)
            .map(|(_, value)| value.clone_value())
            .ok_or_else(|| eyre!("The paused method receiver has expired. Run the command again."))
    }

    pub(crate) fn release_receiver(&self) -> Result<()> {
        self.outputs()?.receiver = None;
        Ok(())
    }

    pub fn insert(&self, output: CliOutput) -> Result<usize> {
        ensure!(
            !output.is_failure(),
            "only successful tool output can be stored"
        );
        let mut outputs = self.outputs()?;
        let index = outputs
            .values
            .last_key_value()
            .map_or(0, |(key, _)| key + 1);
        outputs
            .values
            .insert(index, output.clone_receipt().without_max_share_tokens());
        Ok(index)
    }

    pub(crate) fn insert_call(
        &self,
        id: ChatCallId,
        index: usize,
        output: CliOutput,
    ) -> Result<()> {
        ensure!(
            !output.is_failure(),
            "only successful tool output can be stored"
        );
        let mut outputs = self.outputs()?;
        ensure!(
            !outputs.calls.contains_key(&id) && !outputs.values.contains_key(&index),
            "Duplicate saved result {index} for {id}"
        );
        outputs.calls.insert(id, index);
        outputs
            .values
            .insert(index, output.clone_receipt().without_max_share_tokens());
        Ok(())
    }

    pub(crate) fn save_preview(&self, id: ChatCallId, text: &str) -> Result<()> {
        self.previews
            .lock()
            .map_err(|_| eyre!("Preview store unavailable"))?
            .insert(id, text.chars().take(2048).collect());
        Ok(())
    }
    /// The caller resolves the call against the displayed transcript revision.
    pub fn preview(&self, id: ChatCallId, index: usize) -> Option<String> {
        if self.outputs().ok()?.calls.get(&id) != Some(&index) {
            return None;
        }
        self.previews.lock().ok()?.get(&id).cloned()
    }
    pub fn for_call(&self, id: ChatCallId) -> Result<Option<(usize, CliOutput)>> {
        let outputs = self.outputs()?;
        Ok(outputs
            .calls
            .get(&id)
            .and_then(|i| Some((*i, outputs.values.get(i)?.clone_value()))))
    }

    pub fn get(&self, index: usize) -> Result<CliOutput> {
        let outputs = self.outputs()?;
        let Some(output) = outputs.values.get(&index) else {
            eyre::bail!("no tool result at index {index} in this conversation's live session");
        };
        Ok(output.clone_value())
    }

    pub(crate) fn output_shape(&self, index: usize) -> Result<Option<ShellPipelineShape>> {
        Ok(self
            .outputs()?
            .values
            .get(&index)
            .and_then(ShellPipelineShape::from_output))
    }

    pub(crate) fn list(&self) -> Result<Vec<ShellToolResultInfo>> {
        Ok(self
            .outputs()?
            .values
            .iter()
            .map(|(&index, output)| ShellToolResultInfo {
                index,
                type_name: output
                    .peek_facet()
                    .map(|value| ShellShapeType::display_type_name(value.shape())),
            })
            .collect())
    }

    fn outputs(&self) -> Result<MutexGuard<'_, SavedToolOutputs>> {
        self.outputs
            .lock()
            .map_err(|_| eyre!("the conversation's saved tool results are unavailable"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn paused_receivers_are_local_to_one_attempt_and_never_listed() -> Result<()> {
        let thread = ShellToolResults::default();
        let attempt = Uuid::new_v4();
        thread.pause_receiver(attempt, &CliOutput::facet(17_u64))?;
        assert!(thread.list()?.is_empty());
        assert!(thread.paused_receiver(Uuid::new_v4()).is_err());
        assert!(
            ShellToolResults::default()
                .paused_receiver(attempt)
                .is_err()
        );
        let value = thread.clone().paused_receiver(attempt)?;
        assert_eq!(*value.peek_facet().unwrap().get::<u64>()?, 17);
        thread.release_receiver()?;
        assert!(thread.paused_receiver(attempt).is_err());
        Ok(())
    }

    #[test]
    fn saves_typed_values_at_stable_indexes_and_keeps_threads_separate() -> Result<()> {
        let thread = ShellToolResults::default();
        assert_eq!(thread.insert(CliOutput::facet(["local result"]))?, 0);
        let tool = thread.clone();
        assert_eq!(tool.insert(CliOutput::facet(64_u64))?, 1);
        assert_eq!(
            tool.insert(CliOutput::facet(vec![Arc::new("wrapped".to_owned())]))?,
            2
        );

        assert_eq!(
            thread.get(0)?.peek_facet().unwrap().get::<[&str; 1]>()?,
            &["local result"]
        );
        assert_eq!(tool.get(1)?.peek_facet().unwrap().get::<u64>()?, &64);
        let listed = thread.list()?;
        assert_eq!(
            listed.iter().map(|info| info.index).collect::<Vec<_>>(),
            [0, 1, 2]
        );
        assert_eq!(listed[2].type_name.as_deref(), Some("Vec<String>"));
        assert!(ShellToolResults::default().get(0).is_err());
        Ok(())
    }
}
