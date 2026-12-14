use crate::AGENT_CHAT_SYSTEM_PROMPT_TEMPLATE;
use eyre::Result;
use eyre::WrapErr;
use std::fs;
use std::io::ErrorKind;
use std::io::Write;
use std::path::PathBuf;
use tempfile::NamedTempFile;

/// Persists the instructions copied into new Agent Chat threads in one configuration scope.
#[derive(Debug, Clone)]
pub struct AgentPromptStore {
    directory: PathBuf,
}

impl AgentPromptStore {
    pub fn new(directory: PathBuf) -> Self {
        Self { directory }
    }

    /// Read the saved template, using the built-in instructions on a fresh install.
    pub fn load(&self) -> Result<String> {
        let path = self.directory.join("system-prompt.txt");
        match fs::read_to_string(&path) {
            Ok(prompt) => Ok(prompt),
            Err(error) if error.kind() == ErrorKind::NotFound => {
                Ok(AGENT_CHAT_SYSTEM_PROMPT_TEMPLATE.to_owned())
            }
            Err(error) => Err(error).wrap_err_with(|| {
                format!("Reading the Agent Chat system prompt at {}", path.display())
            }),
        }
    }

    /// Replace the template atomically so new threads always read a complete prompt.
    pub fn save(&self, prompt: &str) -> Result<()> {
        let path = self.directory.join("system-prompt.txt");
        let publish = || {
            fs::create_dir_all(&self.directory)?;
            let mut temporary = NamedTempFile::new_in(&self.directory)?;
            temporary.write_all(prompt.as_bytes())?;
            temporary.as_file().sync_all()?;
            temporary.persist(&path).map_err(|error| error.error)?;
            eyre::Ok(())
        };
        publish()
            .wrap_err_with(|| format!("Saving the Agent Chat system prompt to {}", path.display()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::AgentApprovalRule;
    use crate::AgentApprovalStore;
    use crate::AgentApprovalTarget;
    use crate::AgentArgs;
    use cloud_terrastodon_execution::ExecutionOrigin;
    use teamy_cancellation::CancellationToken;

    #[tokio::test]
    async fn prompt_commands_use_the_supplied_store_and_default_rules() -> Result<()> {
        let directory = tempfile::tempdir()?;
        let store = AgentApprovalStore::new(directory.path().join("agent-chat"));
        assert_eq!(
            store.prompt_store().load()?,
            AGENT_CHAT_SYSTEM_PROMPT_TEMPLATE
        );
        let policy = store.load()?;
        assert_eq!(
            policy.rule(&"agent prompt set".parse::<AgentApprovalTarget>()?),
            AgentApprovalRule::Ask
        );
        assert_eq!(
            policy.rule(&"agent prompt show".parse::<AgentApprovalTarget>()?),
            AgentApprovalRule::Allow
        );
        CancellationToken::new()
            .with_async_scope(async |scope| {
                for tokens in [
                    &["prompt", "set", "Custom instructions"][..],
                    &["prompt", "show"][..],
                ] {
                    let args: AgentArgs = figue::from_slice(tokens).into_result()?.get();
                    let output = args
                        .invoke_with_store(&scope, &store, ExecutionOrigin::Agent)
                        .await?;
                    assert_eq!(
                        output.peek_facet().unwrap().get::<String>()?,
                        "Custom instructions"
                    );
                }
                Ok(())
            })
            .await
    }
}
