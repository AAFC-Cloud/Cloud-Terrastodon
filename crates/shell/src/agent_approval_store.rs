use crate::AgentApprovalPolicy;
use crate::AgentApprovalRule;
use crate::AgentApprovalTarget;
use crate::AgentChatSettings;
use crate::AgentCommandRule;
use crate::AgentPromptStore;
use crate::AgentRuleAddArgs;
use cloud_terrastodon_auth_types::CloudTerrastodonAccountId;
use cloud_terrastodon_pathing::AppDir;
use eyre::Result;
use eyre::WrapErr;
use std::fs;
use std::fs::File;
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
    const COMMAND_RULES_FILE: &str = "command-rules.txt";

    pub fn app_home() -> Self {
        Self::new(AppDir::Config.join("agent-chat"))
    }

    /// Select local Agent Chat settings for an unrestricted or demo account scope.
    pub fn for_demo_scope(account: Option<CloudTerrastodonAccountId>) -> Self {
        match account {
            Some(account) => Self::new(
                AppDir::Config
                    .join("agent-chat")
                    .join("demo")
                    .join(account.to_string()),
            ),
            None => Self::app_home(),
        }
    }

    /// Use a separate app-home directory for an embedded application or tests.
    pub fn new(directory: PathBuf) -> Self {
        Self { directory }
    }

    /// Derive the prompt store from the same local or demo configuration scope.
    pub fn prompt_store(&self) -> AgentPromptStore {
        AgentPromptStore::new(self.directory.clone())
    }

    /// Load the last complete policy, or use built-in defaults for a new installation.
    pub fn load(&self) -> Result<AgentApprovalPolicy> {
        if let Some(_lock) = self.lock_for_read()? {
            return self.load_unlocked();
        }
        let policy = self.load_unlocked();
        // First-time writers create the lock before publishing either file.
        // Retry under that lock if it appeared while this snapshot was read.
        if let Some(_lock) = self.lock_for_read()? {
            self.load_unlocked()
        } else {
            policy
        }
    }

    fn lock_for_read(&self) -> Result<Option<File>> {
        match File::open(self.directory.join("approvals.lock")) {
            Ok(lock) => {
                lock.lock_shared()
                    .wrap_err("Acquiring the Agent Chat approvals read lock")?;
                Ok(Some(lock))
            }
            Err(error) if error.kind() == ErrorKind::NotFound => Ok(None),
            Err(error) => Err(error).wrap_err("Opening the Agent Chat approvals lock"),
        }
    }

    fn load_unlocked(&self) -> Result<AgentApprovalPolicy> {
        let path = self.directory.join("approvals.json");
        let mut policy = match fs::read(&path) {
            Ok(bytes) => facet_json::from_slice(&bytes)
                .wrap_err_with(|| format!("Decoding Agent Chat approvals at {}", path.display())),
            Err(error) if error.kind() == ErrorKind::NotFound => Ok(AgentApprovalPolicy::default()),
            Err(error) => Err(error)
                .wrap_err_with(|| format!("Reading Agent Chat approvals at {}", path.display())),
        }?;
        let path = self.directory.join(Self::COMMAND_RULES_FILE);
        let contents = match fs::read_to_string(&path) {
            Ok(contents) => contents,
            Err(error) if error.kind() == ErrorKind::NotFound => return Ok(policy),
            Err(error) => {
                return Err(error).wrap_err_with(|| {
                    format!("Reading Agent Chat command rules at {}", path.display())
                });
            }
        };
        for (index, line) in contents.lines().enumerate() {
            let line = line.trim();
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            let rule = AgentRuleAddArgs::from_rule_line(line)
                .and_then(AgentRuleAddArgs::into_rule)
                .wrap_err_with(|| {
                    format!(
                        "Reading Agent Chat command rule on line {} of {}",
                        index + 1,
                        path.display()
                    )
                })?;
            policy.add_command_rule(rule);
        }
        Ok(policy)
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

    pub fn add_command_rule(&self, rule: AgentCommandRule) -> Result<AgentApprovalPolicy> {
        self.add_command_rules(vec![rule])
    }

    /// Publish all the rules selected for one pipeline together.
    pub fn add_command_rules(&self, rules: Vec<AgentCommandRule>) -> Result<AgentApprovalPolicy> {
        if rules.is_empty() {
            return self.load();
        }
        let _lock = self.lock_for_update()?;
        let mut policy = self.load_unlocked()?;
        for rule in rules {
            policy.add_command_rule(rule);
        }
        let mut contents = String::new();
        for rule in policy.command_rules() {
            contents.push_str(&AgentRuleAddArgs::rule_line(rule)?);
            contents.push('\n');
        }
        self.replace(Self::COMMAND_RULES_FILE, contents.as_bytes())?;
        Ok(policy)
    }

    /// Change settings against the latest policy in the same transaction as rule edits.
    pub fn update_settings(
        &self,
        update: impl FnOnce(&mut AgentChatSettings),
    ) -> Result<AgentApprovalPolicy> {
        self.update(|policy| update(&mut policy.settings))
    }

    fn update(&self, update: impl FnOnce(&mut AgentApprovalPolicy)) -> Result<AgentApprovalPolicy> {
        let _lock = self.lock_for_update()?;
        let mut policy = self.load_unlocked()?;
        update(&mut policy);
        let contents =
            facet_json::to_string_pretty(&policy).wrap_err("Serializing Agent Chat approvals")?;
        self.replace("approvals.json", contents.as_bytes())?;
        Ok(policy)
    }

    fn lock_for_update(&self) -> Result<File> {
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
        Ok(lock)
    }

    fn replace(&self, file: &str, contents: &[u8]) -> Result<()> {
        let path = self.directory.join(file);
        let publish = || {
            let mut temporary = NamedTempFile::new_in(&self.directory)?;
            temporary.write_all(contents)?;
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
    use crate::CloudTerrastodonShellExpression;
    use std::collections::BTreeMap;

    #[test]
    fn persists_cli_rules_and_settings_together_across_reloads() -> Result<()> {
        let directory = tempfile::tempdir()?;
        let first = AgentApprovalStore::new(directory.path().to_path_buf());
        let second = AgentApprovalStore::new(directory.path().to_path_buf());
        let personal = AgentCommandRule::new(
            "az rg list",
            BTreeMap::from([
                (
                    "account".to_owned(),
                    r#"a value with \ | ' " quotes"#.to_owned(),
                ),
                ("tenant".to_owned(), "personal".to_owned()),
            ]),
            AgentApprovalRule::Allow,
        )?;
        let echo = AgentCommandRule::new("echo", BTreeMap::new(), AgentApprovalRule::Allow)?;
        let exact_echo = r#"echo "a | \"quote\"" """#
            .parse::<CloudTerrastodonShellExpression>()?
            .single_stage()?
            .exact_permit_rule()?;
        let echo_no_arguments = "echo"
            .parse::<CloudTerrastodonShellExpression>()?
            .single_stage()?
            .exact_permit_rule()?;
        first.add_command_rules(vec![
            personal.clone(),
            echo.clone(),
            exact_echo.clone(),
            echo_no_arguments.clone(),
        ])?;
        second.update_settings(|settings| settings.force_approval = true)?;

        let rules_file = directory
            .path()
            .join(AgentApprovalStore::COMMAND_RULES_FILE);
        let text = fs::read_to_string(&rules_file)?;
        assert_eq!(text.lines().count(), 4);
        assert!(
            text.lines()
                .all(|line| line.starts_with("rule add ") && line.contains("--action allow"))
        );
        fs::write(
            &rules_file,
            text.replace("--action allow", "--action permit"),
        )?;
        let reopened = first.load()?;
        assert_eq!(
            reopened.command_rules(),
            &[
                personal.clone(),
                echo,
                exact_echo.clone(),
                echo_no_arguments.clone()
            ],
        );
        assert!(reopened.settings.force_approval);

        let deny_echo = AgentCommandRule::new("echo", BTreeMap::new(), AgentApprovalRule::Deny)?;
        second.add_command_rule(deny_echo.clone())?;
        assert_eq!(
            first.load()?.command_rules(),
            &[personal, deny_echo, exact_echo, echo_no_arguments],
        );
        assert!(first.load()?.settings.force_approval);
        Ok(())
    }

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
