use crate::AGENT_CHAT_SYSTEM_PROMPT_TEMPLATE;
use crate::BUILT_IN_SYSTEM_PROMPT_UPDATED_AT;
use crate::SystemPromptSelection;
use eyre::Result;
use eyre::WrapErr;
use jiff::Timestamp;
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
        Ok(self.selection()?.text().to_owned())
    }
    pub fn selection(&self) -> Result<SystemPromptSelection> {
        let path = self.directory.join("system-prompt.json");
        match fs::read_to_string(&path) {
            Ok(json) => {
                return facet_json::from_str(&json)
                    .wrap_err("Reading saved system prompt selection");
            }
            Err(e) if e.kind() == ErrorKind::NotFound => {}
            Err(e) => return Err(e.into()),
        }
        let legacy = self.directory.join("system-prompt.txt");
        let text = match fs::read_to_string(&legacy) {
            Ok(text) => text,
            Err(e) if e.kind() == ErrorKind::NotFound => {
                return Ok(SystemPromptSelection::BuiltInDefault);
            }
            Err(e) => return Err(e.into()),
        };
        let selection = if text == AGENT_CHAT_SYSTEM_PROMPT_TEMPLATE {
            SystemPromptSelection::BuiltInDefault
        } else {
            SystemPromptSelection::Customized {
                text,
                updated_at: fs::metadata(legacy)?
                    .modified()
                    .ok()
                    .and_then(|t| Timestamp::try_from(t).ok())
                    .unwrap_or_else(Timestamp::now),
                based_on_built_in_date: "legacy".into(),
            }
        };
        // A concurrent save must win over a first-load migration.
        let temp = self.encode(&selection)?;
        match temp.persist_noclobber(&path) {
            Ok(_) => Ok(selection),
            Err(e) if e.error.kind() == ErrorKind::AlreadyExists => {
                Ok(facet_json::from_str(&fs::read_to_string(path)?)?)
            }
            Err(e) => Err(e.error.into()),
        }
    }
    fn encode(&self, selection: &SystemPromptSelection) -> Result<NamedTempFile> {
        fs::create_dir_all(&self.directory)?;
        let mut temp = NamedTempFile::new_in(&self.directory)?;
        temp.write_all(facet_json::to_string(selection)?.as_bytes())?;
        temp.as_file().sync_all()?;
        Ok(temp)
    }
    pub fn save(&self, prompt: &str) -> Result<()> {
        let selection = if prompt == AGENT_CHAT_SYSTEM_PROMPT_TEMPLATE {
            SystemPromptSelection::BuiltInDefault
        } else {
            SystemPromptSelection::Customized {
                text: prompt.to_owned(),
                updated_at: Timestamp::now(),
                based_on_built_in_date: BUILT_IN_SYSTEM_PROMPT_UPDATED_AT.into(),
            }
        };
        self.encode(&selection)?
            .persist(self.directory.join("system-prompt.json"))
            .map_err(|e| e.error)?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::AgentApprovalRule;
    use crate::AgentApprovalStore;
    use crate::AgentArgs;
    use crate::CloudTerrastodonShellExpression;
    use cloud_terrastodon_execution::ExecutionOrigin;
    use teamy_cancellation::CancellationToken;

    #[test]
    fn legacy_selection_tracks_or_preserves() -> Result<()> {
        for text in [AGENT_CHAT_SYSTEM_PROMPT_TEMPLATE, "  custom 🌱\r\n"] {
            let dir = tempfile::tempdir()?;
            let legacy = dir.path().join("system-prompt.txt");
            fs::write(&legacy, text)?;
            let store = AgentPromptStore::new(dir.path().into());
            let selection = store.selection()?;
            assert_eq!(
                selection.built_in_newer(),
                text != AGENT_CHAT_SYSTEM_PROMPT_TEMPLATE
            );
            fs::write(legacy, "stale")?;
            assert_eq!(store.selection()?, selection);
            assert_eq!(store.load()?, text);
            store.save(AGENT_CHAT_SYSTEM_PROMPT_TEMPLATE)?;
            assert_eq!(store.selection()?, SystemPromptSelection::BuiltInDefault);
        }
        Ok(())
    }
    #[tokio::test]
    async fn prompt_commands_use_the_supplied_store_and_default_rules() -> Result<()> {
        let directory = tempfile::tempdir()?;
        let store = AgentApprovalStore::new(directory.path().join("agent-chat"));
        assert_eq!(
            store.prompt_store().load()?,
            AGENT_CHAT_SYSTEM_PROMPT_TEMPLATE
        );
        let policy = store.load()?;
        for source in ["agent prompt set changed", "agent prompt show"] {
            let command: CloudTerrastodonShellExpression = source.parse()?;
            assert_eq!(
                command
                    .single_stage()?
                    .evaluate(&policy)?
                    .evaluation
                    .effective_rule,
                AgentApprovalRule::Ask
            );
        }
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
