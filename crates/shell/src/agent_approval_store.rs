use crate::AgentApprovalPolicy;
use crate::AgentApprovalRule;
use crate::AgentApprovalTarget;
use crate::AgentChatSettings;
use cloud_terrastodon_pathing::AppDir;
use eyre::Result;
use eyre::WrapErr;
use std::fs;
use std::fs::OpenOptions;
use std::io::ErrorKind;
use std::io::Write;
use std::path::PathBuf;
use tempfile::NamedTempFile;

/// Stores Agent Chat approval rules in the user's local configuration.
#[derive(Debug, Clone)]
pub struct AgentApprovalStore {
    directory: PathBuf,
}

impl AgentApprovalStore {
    pub fn app_home() -> Self {
        Self::new(AppDir::Config.join("agent-chat"))
    }

    /// Use a separate app-home directory for an embedded application or tests.
    pub fn new(directory: PathBuf) -> Self {
        Self { directory }
    }

    /// Load the last complete policy, or use built-in defaults for a new installation.
    pub fn load(&self) -> Result<AgentApprovalPolicy> {
        let path = self.directory.join("approvals.json");
        match fs::read(&path) {
            Ok(bytes) => facet_json::from_slice(&bytes)
                .wrap_err_with(|| format!("Decoding Agent Chat approvals at {}", path.display())),
            Err(error) if error.kind() == ErrorKind::NotFound => Ok(AgentApprovalPolicy::default()),
            Err(error) => Err(error)
                .wrap_err_with(|| format!("Reading Agent Chat approvals at {}", path.display())),
        }
    }

    /// Save one choice against the latest policy so separate windows and CLI
    /// processes can edit different gates without overwriting one another.
    pub fn set(
        &self,
        target: &AgentApprovalTarget,
        rule: AgentApprovalRule,
    ) -> Result<AgentApprovalPolicy> {
        let target: AgentApprovalTarget = target.name().parse()?;
        self.update(|policy| policy.set(&target, rule))
    }

    /// Change settings against the latest policy in the same transaction as rule edits.
    pub fn update_settings(
        &self,
        update: impl FnOnce(&mut AgentChatSettings),
    ) -> Result<AgentApprovalPolicy> {
        self.update(|policy| update(&mut policy.settings))
    }

    fn update(&self, update: impl FnOnce(&mut AgentApprovalPolicy)) -> Result<AgentApprovalPolicy> {
        fs::create_dir_all(&self.directory)
            .wrap_err_with(|| format!("Creating {}", self.directory.display()))?;
        let lock = OpenOptions::new()
            .read(true)
            .write(true)
            .create(true)
            .truncate(false)
            .open(self.directory.join("approvals.lock"))
            .wrap_err("Opening the Agent Chat approvals lock")?;
        lock.lock()
            .wrap_err("Acquiring the Agent Chat approvals lock")?;
        let mut policy = self.load()?;
        update(&mut policy);
        self.save(&policy)?;
        Ok(policy)
    }

    fn save(&self, policy: &AgentApprovalPolicy) -> Result<()> {
        let path = self.directory.join("approvals.json");
        let publish = || {
            let mut temporary = NamedTempFile::new_in(&self.directory)?;
            temporary.write_all(facet_json::to_string_pretty(policy)?.as_bytes())?;
            temporary.as_file().sync_all()?;
            temporary.persist(&path).map_err(|error| error.error)?;
            eyre::Ok(())
        };
        publish().wrap_err_with(|| format!("Saving Agent Chat approvals to {}", path.display()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_override_survives_reopening_and_edits_to_other_targets() -> Result<()> {
        let directory = tempfile::tempdir()?;
        let first = AgentApprovalStore::new(directory.path().to_path_buf());
        let second = AgentApprovalStore::new(directory.path().to_path_buf());
        let target: AgentApprovalTarget = "az resource-group list".parse()?;
        let original = first.load()?;
        assert_eq!(original.rule(&target), AgentApprovalRule::Ask);
        assert_eq!(
            original.rule(&AgentApprovalTarget::ShellTool),
            AgentApprovalRule::Allow
        );

        first.set(&target, AgentApprovalRule::Allow)?;
        second.set(&AgentApprovalTarget::ToolResult, AgentApprovalRule::Deny)?;
        let latest = first.load()?;
        assert_eq!(latest.rule(&target), AgentApprovalRule::Allow);
        assert_eq!(
            latest.rule(&AgentApprovalTarget::ToolResult),
            AgentApprovalRule::Deny
        );
        assert_eq!(original.rule(&target), AgentApprovalRule::Ask);

        second.update_settings(|settings| {
            settings.max_result_bytes = 8000;
            settings.force_approval = true;
        })?;
        let latest = first.load()?;
        assert_eq!(latest.settings.max_result_bytes, 8000);
        assert_eq!(latest.configured_rule(&target), AgentApprovalRule::Allow);
        assert_eq!(latest.rule(&target), AgentApprovalRule::Ask);
        assert_eq!(
            latest.rule(&AgentApprovalTarget::ToolResult),
            AgentApprovalRule::Deny
        );
        first.set(&AgentApprovalTarget::ShellTool, AgentApprovalRule::Ask)?;
        assert_eq!(second.load()?.settings, latest.settings);
        Ok(())
    }
}
