use crate::AgentApprovalPolicy;
use crate::AgentApprovalRule;
use crate::AgentApprovalTarget;
use crate::AgentChatSettings;
use crate::AgentCommandRule;
use crate::AgentPromptStore;
use crate::AgentRuleAddArgs;
use crate::AgentRuleId;
use crate::AgentRuleRecord;
use crate::agent_rule_catalog::AgentRuleCatalog;
use cloud_terrastodon_auth_types::CloudTerrastodonAccountId;
use cloud_terrastodon_execution::ExecutionOrigin;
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
        let legacy = if policy.catalog.is_none() {
            self.load_legacy_rules()?
        } else {
            Vec::new()
        };
        policy.reconcile_rules(legacy)?;
        Ok(policy)
    }

    fn load_legacy_rules(&self) -> Result<Vec<AgentCommandRule>> {
        let path = self.directory.join(Self::COMMAND_RULES_FILE);
        let contents = match fs::read_to_string(&path) {
            Ok(contents) => contents,
            Err(error) if error.kind() == ErrorKind::NotFound => return Ok(Vec::new()),
            Err(error) => {
                return Err(error).wrap_err_with(|| {
                    format!("Reading Agent Chat command rules at {}", path.display())
                });
            }
        };
        let mut rules = Vec::new();
        for (index, line) in contents.lines().enumerate() {
            let line = line.trim();
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            let rule = AgentRuleAddArgs::from_rule_line(line)
                .and_then(AgentRuleAddArgs::into_saved_rule)
                .wrap_err_with(|| {
                    format!(
                        "Reading Agent Chat command rule on line {} of {}",
                        index + 1,
                        path.display()
                    )
                })?;
            rules.push(rule);
        }
        Ok(rules)
    }

    /// Save one choice against the latest policy so separate windows and CLI
    /// processes can edit different gates without overwriting one another.
    pub fn set(
        &self,
        target: &AgentApprovalTarget,
        rule: AgentApprovalRule,
    ) -> Result<AgentApprovalPolicy> {
        let target: AgentApprovalTarget = target.name().parse()?;
        self.update(|policy| {
            policy.set(&target, rule);
            Ok(())
        })
        .map(|(policy, ())| policy)
    }

    /// Save a user rule or revision for review.
    pub fn propose_command_rule(
        &self,
        id: Option<&AgentRuleId>,
        rule: AgentCommandRule,
    ) -> Result<AgentRuleRecord> {
        self.propose_command_rule_as(id, rule, ExecutionOrigin::User)
    }

    pub(crate) fn propose_command_rule_as(
        &self,
        id: Option<&AgentRuleId>,
        rule: AgentCommandRule,
        origin: ExecutionOrigin,
    ) -> Result<AgentRuleRecord> {
        self.update(|policy| Self::catalog_mut(policy)?.save_command(id, rule, false, origin))
            .map(|(_, record)| record)
    }

    /// Publish rules the human explicitly chose to enable during pipeline review.
    pub fn enable_command_rules(
        &self,
        rules: Vec<AgentCommandRule>,
    ) -> Result<AgentApprovalPolicy> {
        if rules.is_empty() {
            return self.load();
        }
        self.update(|policy| {
            let catalog = Self::catalog_mut(policy)?;
            for rule in rules {
                catalog.save_command(None, rule, true, ExecutionOrigin::User)?;
            }
            Ok(())
        })
        .map(|(policy, ())| policy)
    }

    /// Apply an explicit review decision to exactly the revision the user saw.
    pub fn review_rule(
        &self,
        id: &AgentRuleId,
        revision: u32,
        enabled: bool,
    ) -> Result<AgentApprovalPolicy> {
        self.update(|policy| Self::catalog_mut(policy)?.review(id, revision, enabled))
            .map(|(policy, ())| policy)
    }

    /// Change settings against the latest policy in the same transaction as rule edits.
    pub fn update_settings(
        &self,
        update: impl FnOnce(&mut AgentChatSettings),
    ) -> Result<AgentApprovalPolicy> {
        self.update(|policy| {
            update(&mut policy.settings);
            Ok(())
        })
        .map(|(policy, ())| policy)
    }

    fn catalog_mut(policy: &mut AgentApprovalPolicy) -> Result<&mut AgentRuleCatalog> {
        policy
            .catalog
            .as_mut()
            .ok_or_else(|| eyre::eyre!("Agent Chat rule catalogue was not loaded"))
    }

    fn update<T>(
        &self,
        update: impl FnOnce(&mut AgentApprovalPolicy) -> Result<T>,
    ) -> Result<(AgentApprovalPolicy, T)> {
        let _lock = self.lock_for_update()?;
        let mut policy = self.load_unlocked()?;
        let result = update(&mut policy)?;
        policy.refresh_rules();
        let contents =
            facet_json::to_string_pretty(&policy).wrap_err("Serializing Agent Chat approvals")?;
        self.replace("approvals.json", contents.as_bytes())?;
        Ok((policy, result))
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
    use crate::AgentRuleState;
    use crate::CloudTerrastodonShellExpression;
    use std::collections::BTreeMap;

    #[test]
    fn migrates_legacy_cli_rules_and_settings_together_across_reloads() -> Result<()> {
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
        let lines = [&personal, &echo, &exact_echo, &echo_no_arguments]
            .into_iter()
            .map(AgentRuleAddArgs::rule_line)
            .collect::<Result<Vec<_>>>()?;
        let rules_file = directory
            .path()
            .join(AgentApprovalStore::COMMAND_RULES_FILE);
        fs::write(
            &rules_file,
            lines
                .join("\n")
                .replace("--action allow", "--action permit"),
        )?;
        let mut legacy = AgentApprovalPolicy::default();
        legacy.settings.default_rules.azure_explicit_identity = false;
        fs::write(
            directory.path().join("approvals.json"),
            facet_json::to_string_pretty(&legacy)?,
        )?;
        second.update_settings(|settings| settings.force_approval = true)?;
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
        assert!(!reopened.settings.default_rules.azure_explicit_identity);
        assert!(
            reopened
                .settings
                .default_rules
                .azure_devops_explicit_identity
        );
        assert!(
            reopened
                .rule_records()
                .iter()
                .all(|record| record.current.state != AgentRuleState::DisabledAwaitingReview)
        );

        let deny_echo = AgentCommandRule::new("echo", BTreeMap::new(), AgentApprovalRule::Deny)?;
        second.enable_command_rules(vec![deny_echo.clone()])?;
        // Once the catalog is saved, the legacy file is an archive.
        fs::write(&rules_file, "# legacy archive")?;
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
        second.review_rule(&"built-in:azure-explicit-identity".parse()?, 1, false)?;
        let latest = first.load()?;
        assert_eq!(latest.settings.max_result_bytes, 8000);
        assert!(!latest.settings.default_rules.azure_explicit_identity);
        assert!(latest.settings.default_rules.azure_devops_explicit_identity);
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

    #[test]
    fn pending_revisions_preserve_the_last_reviewed_permission() -> Result<()> {
        let directory = tempfile::tempdir()?;
        let store = AgentApprovalStore::new(directory.path().to_path_buf());
        let id: AgentRuleId = "custom-echo".parse()?;
        let deny = AgentCommandRule::new("echo", BTreeMap::new(), AgentApprovalRule::Deny)?;
        let allow = AgentCommandRule::new("echo", BTreeMap::new(), AgentApprovalRule::Allow)?;
        let command = crate::AgentShellCommand::resolve("echo")?;
        let proposal = store.propose_command_rule(Some(&id), deny.clone())?;
        assert_eq!(
            proposal.current.state,
            AgentRuleState::DisabledAwaitingReview
        );
        assert!(store.load()?.command_rules().is_empty());

        store.review_rule(&id, proposal.current.revision, true)?;
        assert_eq!(
            store
                .load()?
                .evaluate_command(command, &BTreeMap::new())
                .effective_rule,
            AgentApprovalRule::Deny
        );

        let replacement = store.propose_command_rule(Some(&id), allow.clone())?;
        assert_eq!(replacement.id, id);
        assert!(replacement.current.revision > proposal.current.revision);
        assert_eq!(
            replacement.current.state,
            AgentRuleState::DisabledAwaitingReview
        );
        assert_eq!(store.load()?.command_rules(), [deny]);
        assert!(
            store
                .review_rule(&id, proposal.current.revision, false)
                .is_err()
        );

        store.review_rule(&id, replacement.current.revision, false)?;
        let policy = store.load()?;
        assert!(policy.command_rules().is_empty());
        let record = policy
            .rule_records()
            .iter()
            .find(|record| record.id == id)
            .unwrap();
        assert_eq!(record.current.state, AgentRuleState::Disabled);
        assert!(record.previous.is_none());
        let reserved = "built-in:azure-explicit-identity".parse()?;
        assert!(
            store
                .propose_command_rule(Some(&reserved), allow)
                .unwrap_err()
                .to_string()
                .contains("reserved built-in: prefix")
        );
        Ok(())
    }

    #[test]
    fn unresolved_saved_rules_survive_reload_and_can_be_retargeted_for_review() -> Result<()> {
        let directory = tempfile::tempdir()?;
        fs::write(
            directory
                .path()
                .join(AgentApprovalStore::COMMAND_RULES_FILE),
            concat!(
                "rule add --command 'removed command' --action deny\n",
                "rule add --command echo --arg retired --arg-value yes --action deny\n",
                "rule add --command echo --exact-arguments '--retired yes' --action deny\n",
                "rule add --command echo --exact-arguments hello --action deny\n",
            ),
        )?;
        let store = AgentApprovalStore::new(directory.path().to_path_buf());
        store.update_settings(|settings| settings.force_approval = false)?;
        let policy = store.load()?;
        let unresolved: Vec<_> = policy
            .rule_records()
            .iter()
            .filter(|record| record.current.diagnostic.is_some())
            .collect();
        assert_eq!(unresolved.len(), 3);
        assert!(
            unresolved
                .iter()
                .all(|record| record.current.state == AgentRuleState::Enabled
                    && record.active().is_none())
        );
        assert!(
            unresolved[0]
                .current
                .diagnostic
                .as_ref()
                .unwrap()
                .contains("removed command")
        );
        assert!(
            unresolved[1]
                .current
                .diagnostic
                .as_ref()
                .unwrap()
                .contains("--retired")
        );
        assert!(
            unresolved[2]
                .current
                .diagnostic
                .as_ref()
                .unwrap()
                .contains("--retired")
        );
        let stage: CloudTerrastodonShellExpression = "echo hello".parse()?;
        assert_eq!(
            stage.approval_evaluations(&policy)?[0]
                .evaluation
                .effective_rule,
            AgentApprovalRule::Deny
        );

        let id = &unresolved[0].id;
        assert!(
            store
                .review_rule(id, unresolved[0].current.revision, true)
                .is_err()
        );
        let replacement = AgentCommandRule::new("time", BTreeMap::new(), AgentApprovalRule::Deny)?;
        assert!(
            store
                .propose_command_rule_as(Some(id), replacement.clone(), ExecutionOrigin::Agent)
                .is_err()
        );
        let proposed = store.propose_command_rule(Some(id), replacement)?;
        assert_eq!(&proposed.id, id);
        assert_eq!(
            proposed.current.state,
            AgentRuleState::DisabledAwaitingReview
        );
        assert!(proposed.active().is_none());
        let reviewed = store.review_rule(id, proposed.current.revision, true)?;
        assert_eq!(reviewed.command_rules().len(), 2);
        Ok(())
    }
}
