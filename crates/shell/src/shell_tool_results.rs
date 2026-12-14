use crate::ShellPipelineShape;
use crate::ShellShapeType;
use crate::shell_tool_result_info::ShellToolResultInfo;
use cloud_terrastodon_app::CliOutput;
use eyre::Result;
use eyre::ensure;
use eyre::eyre;
use std::sync::Arc;
use std::sync::Mutex;
use std::sync::MutexGuard;

/// The command results saved by one conversation. A result's index stays stable
/// for the life of the conversation, including when sharing with the model is denied.
#[derive(Clone, Default)]
pub struct ShellToolResults {
    pub context: Arc<cloud_terrastodon_ollama::OllamaContext>,
    /// Private to this live chat. No notebook or other thread receives these handles.
    pub(crate) variables: Arc<tokio::sync::Mutex<crate::ShellVariables>>,
    outputs: Arc<Mutex<Vec<CliOutput>>>,
}

impl ShellToolResults {
    pub fn insert(&self, output: CliOutput) -> Result<usize> {
        ensure!(
            !output.is_failure(),
            "only successful tool output can be stored"
        );
        let mut outputs = self.outputs()?;
        let index = outputs.len();
        outputs.push(output.without_max_share_tokens());
        Ok(index)
    }

    pub fn get(&self, index: usize) -> Result<CliOutput> {
        let outputs = self.outputs()?;
        let Some(output) = outputs.get(index) else {
            eyre::bail!("no tool result at index {index} in this conversation");
        };
        Ok(output.clone_value())
    }

    pub(crate) fn output_shape(&self, index: usize) -> Result<Option<ShellPipelineShape>> {
        Ok(self
            .outputs()?
            .get(index)
            .and_then(ShellPipelineShape::from_output))
    }

    pub(crate) fn list(&self) -> Result<Vec<ShellToolResultInfo>> {
        Ok(self
            .outputs()?
            .iter()
            .enumerate()
            .map(|(index, output)| ShellToolResultInfo {
                index,
                type_name: output
                    .peek_facet()
                    .map(|value| ShellShapeType::display_type_name(value.shape())),
            })
            .collect())
    }

    fn outputs(&self) -> Result<MutexGuard<'_, Vec<CliOutput>>> {
        self.outputs
            .lock()
            .map_err(|_| eyre!("the conversation's saved tool results are unavailable"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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
