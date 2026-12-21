use crate::AgentApprovalPolicy;
use crate::AgentApprovalRule;
use crate::AgentApprovalTarget;
use crate::AgentChatSettings;
use crate::AgentModelDefaults;
use crate::AgentPromptStore;
use crate::AgentRuleId;
use crate::AgentRuleRecord;
use crate::NotebookStore;
use crate::ShellRuleExpression;
use crate::agent_rule_catalog::AgentRuleCatalog;
use cloud_terrastodon_auth_types::CloudTerrastodonAccountId;
use cloud_terrastodon_pathing::AppDir;
use eyre::Result;
use eyre::WrapErr;
use facet_value::Value;
use std::fs;
use std::fs::File;
use std::fs::OpenOptions;
use std::io::ErrorKind;
use std::io::Write;
use std::path::PathBuf;
use tempfile::NamedTempFile;

/// Stores Agent Chat approval settings and active `ct` shell rules in local configuration.
///
/// Historical decisions and usage counts live separately in
/// [`cloud_terrastodon_execution::OperationAuthorizationDecisionLog`].
#[derive(Debug, Clone)]
pub struct AgentApprovalStore {
    directory: PathBuf,
}

static RULES_GENERATION: std::sync::Mutex<std::collections::BTreeMap<PathBuf, u64>> =
    std::sync::Mutex::new(std::collections::BTreeMap::new());
impl AgentApprovalStore {
    /// The in-process generation covers rapid consecutive replacements. File
    /// metadata also detects policy updates from another CLI or GUI process.
    pub(crate) async fn revision(&self) -> Result<(u64, Option<(std::time::SystemTime, u64)>)> {
        let file = match tokio::fs::metadata(self.directory.join("approvals.json")).await {
            Ok(metadata) => Some((metadata.modified()?, metadata.len())),
            Err(error) if error.kind() == ErrorKind::NotFound => None,
            Err(error) => return Err(error).wrap_err("Checking saved authorization rules"),
        };
        Ok((self.generation(), file))
    }

    /// In-process changes to this workspace's policy, independent of other demo accounts.
    pub fn generation(&self) -> u64 {
        RULES_GENERATION
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .get(&self.directory)
            .copied()
            .unwrap_or_default()
    }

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

    pub fn chats(&self) -> crate::agent_chat::ChatStore {
        crate::agent_chat::ChatStore::new(self.directory.join("chats"))
    }

    pub fn repos(&self) -> crate::RepoStore {
        crate::RepoStore::new(self.directory.clone())
    }
    pub(crate) fn directory(&self) -> &std::path::Path {
        &self.directory
    }

    /// Derive the prompt store from the same local or demo configuration scope.
    pub fn prompt_store(&self) -> AgentPromptStore {
        AgentPromptStore::new(self.directory.clone())
    }

    /// Derive the event-sourced Notebook store from the same local or demo configuration scope.
    pub fn notebook_store(&self) -> NotebookStore {
        NotebookStore::new(self.directory.join("notebooks"))
    }

    /// Backing path for the event-sourced authorization decision log in this configuration scope.
    pub fn decision_log_path(&self) -> PathBuf {
        self.directory.join("decision-log.ndjson")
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
        let mut legacy_descriptions = Vec::new();
        let mut policy = match fs::read(&path) {
            Ok(bytes) => {
                let context = || format!("Decoding Agent Chat approvals at {}", path.display());
                let value: Value = facet_json::from_slice(&bytes).wrap_err_with(context)?;
                match facet_json::from_slice::<AgentApprovalPolicy>(&bytes) {
                    Ok(policy) => Self::migrate_legacy_settings(policy, &value),
                    Err(error) if Self::legacy_schema(&value) => {
                        let (recovered, records) = Self::recover_legacy_approvals(value)
                            .wrap_err_with(|| {
                                format!("Migrating pre-revamp approvals after {error}")
                            })
                            .wrap_err_with(context)?;
                        legacy_descriptions.extend(records);
                        recovered
                    }
                    Err(error) => return Err(error).wrap_err_with(context),
                }
            }
            Err(error) if error.kind() == ErrorKind::NotFound => AgentApprovalPolicy::default(),
            Err(error) => {
                return Err(error).wrap_err_with(|| {
                    format!("Reading Agent Chat approvals at {}", path.display())
                });
            }
        };
        if policy.catalog.is_none() {
            legacy_descriptions.extend(self.load_legacy_command_lines()?);
        }
        policy.reconcile_rules(legacy_descriptions)?;
        eyre::ensure!(
            AgentRuleCatalog::baseline_valid(policy.shell_rules()),
            "Invalid mandatory authorization baseline"
        );
        Ok(policy)
    }

    /// Convert pre-token settings fields from an approvals.json that now decodes successfully.
    fn migrate_legacy_settings(
        mut policy: AgentApprovalPolicy,
        value: &Value,
    ) -> AgentApprovalPolicy {
        let Some(settings) = value
            .as_object()
            .and_then(|object| object.get("settings"))
            .and_then(|settings| settings.as_object())
        else {
            return policy;
        };
        let number = |key: &str| {
            settings
                .get(key)
                .and_then(|value| value.as_number())
                .and_then(|number| number.to_u64())
        };
        if let Some(bytes) = number("max_result_bytes")
            && settings.get("max_result_tokens").is_none()
        {
            policy.settings.max_result_tokens = (bytes as usize).div_ceil(4);
        }
        if let Some(bytes) = number("unknown_context_bytes")
            && settings.get("unknown_context_tokens").is_none()
        {
            policy.settings.unknown_context_tokens = (bytes as usize).div_ceil(4);
        }
        policy
    }

    /// A legacy settings key must never downgrade a mixed or damaged current
    /// catalogue. Every record must be recognizably from the old schema.
    fn legacy_schema(value: &Value) -> bool {
        let Some(root) = value.as_object() else {
            return false;
        };
        let defaults = root
            .get("settings")
            .and_then(Value::as_object)
            .and_then(|settings| settings.get("default_rules"))
            .is_some_and(|rules| rules.as_object().is_some());
        let Some(catalog) = root.get("catalog") else {
            return defaults;
        };
        let Some(records) = catalog
            .as_object()
            .and_then(|c| c.get("records"))
            .and_then(Value::as_array)
        else {
            return false;
        };
        let mut legacy_command = false;
        for record in records.iter() {
            let Some(record) = record.as_object() else {
                return false;
            };
            let Some(definition) = record
                .get("current")
                .and_then(Value::as_object)
                .and_then(|r| r.get("definition"))
                .and_then(Value::as_object)
            else {
                return false;
            };
            if definition.len() != 1 || record.get("previous").is_some_and(|r| !r.is_null()) {
                return false;
            }
            if definition
                .get("built-in")
                .is_some_and(|rule| rule.as_string().is_some())
            {
                continue;
            }
            let Some(command) = definition.get("command").and_then(Value::as_object) else {
                return false;
            };
            if command.get("command").and_then(Value::as_string).is_none()
                || command.get("action").and_then(Value::as_string).is_none()
                || command
                    .get("arguments")
                    .and_then(Value::as_object)
                    .is_none()
            {
                return false;
            }
            legacy_command = true;
        }
        defaults || legacy_command
    }

    fn recover_legacy_approvals(mut value: Value) -> Result<(AgentApprovalPolicy, Vec<String>)> {
        let object = value
            .as_object_mut()
            .ok_or_else(|| eyre::eyre!("Malformed approval policy"))?;
        let mut legacy = Vec::new();
        if let Some(catalog) = object.remove("catalog") {
            let records = catalog
                .as_object()
                .and_then(|c| c.get("records"))
                .and_then(Value::as_array)
                .ok_or_else(|| eyre::eyre!("Malformed legacy catalogue"))?;
            for record in records.iter() {
                let fields = record
                    .as_object()
                    .ok_or_else(|| eyre::eyre!("Malformed legacy rule"))?;
                let id = fields
                    .get("id")
                    .and_then(Value::as_string)
                    .ok_or_else(|| eyre::eyre!("Missing legacy rule ID"))?
                    .as_str();
                let current = fields
                    .get("current")
                    .and_then(Value::as_object)
                    .ok_or_else(|| eyre::eyre!("Missing legacy revision for {id}"))?;
                let definition = current
                    .get("definition")
                    .and_then(Value::as_object)
                    .ok_or_else(|| eyre::eyre!("Missing legacy definition for {id}"))?;
                if definition.get("built-in").is_some() {
                    eyre::ensure!(
                        id.starts_with("built-in:"),
                        "Malformed legacy built-in {id}"
                    );
                    continue;
                }
                let action = definition
                    .get("command")
                    .and_then(Value::as_object)
                    .and_then(|command| command.get("action"))
                    .and_then(Value::as_string)
                    .ok_or_else(|| eyre::eyre!("Missing action for legacy rule {id}"))?
                    .as_str()
                    .parse::<AgentApprovalRule>()?;
                let state = current
                    .get("state")
                    .and_then(Value::as_string)
                    .map(|s| s.as_str());
                eyre::ensure!(
                    !id.starts_with("built-in:")
                        && (action != AgentApprovalRule::Deny
                            || matches!(state, Some("disabled" | "disabled-awaiting-review"))),
                    "Cannot safely migrate legacy rule {id}. Review active denials before converting the catalogue."
                );
                legacy.push(format!("{id}: {}", facet_json::to_string(record)?));
            }
        }
        // Decode every surviving gate and setting with the normal typed decoder.
        let policy = facet_json::from_str(&facet_json::to_string(&value)?)?;
        Ok((Self::migrate_legacy_settings(policy, &value), legacy))
    }

    fn load_legacy_command_lines(&self) -> Result<Vec<String>> {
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
        for line in contents.lines() {
            let line = line.trim();
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            rules.push(line.to_owned());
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

    /// Save a user `ct` shell rule proposal (or revision) awaiting human review.
    pub fn propose_shell_rule(
        &self,
        id: Option<&AgentRuleId>,
        expression: ShellRuleExpression,
        description: Option<String>,
    ) -> Result<AgentRuleRecord> {
        self.update(|policy| {
            Self::catalog_mut(policy)?.save_shell_rule(id, expression, description, false)
        })
        .map(|(_, record)| record)
    }

    /// Publish `ct` shell rules the human explicitly chose to enable during pipeline review.
    pub fn enable_shell_rules(
        &self,
        rules: Vec<ShellRuleExpression>,
    ) -> Result<AgentApprovalPolicy> {
        self.publish_review_rules(rules, || Ok(()))
    }
    /// Validate the full edit against the locked catalogue, then journal before publishing.
    pub(crate) fn publish_review_rules(
        &self,
        rules: Vec<ShellRuleExpression>,
        journal: impl FnOnce() -> Result<()>,
    ) -> Result<AgentApprovalPolicy> {
        if rules.is_empty() {
            journal()?;
            return self.load();
        }
        self.update(|policy| {
            let mut active = policy
                .shell_rules()
                .iter()
                .map(|r| r.expression.clone())
                .collect::<Vec<_>>();
            let catalog = Self::catalog_mut(policy)?;
            for expression in rules {
                if active.contains(&expression) {
                    continue;
                }
                active.push(expression.clone());
                catalog.save_shell_rule(None, expression, None, true)?;
            }
            journal()
        })
        .map(|(policy, ())| policy)
    }

    /// Remove a disabled rule under the same lock as a review, returning the deleted revision.
    pub fn delete_rule(&self, id: &AgentRuleId, revision: u32) -> Result<AgentRuleRecord> {
        self.update(|policy| Self::catalog_mut(policy)?.remove_rule(id, revision))
            .map(|(_, record)| record)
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

    /// Save context window or result sharing defaults for one model.
    pub fn set_model_defaults(
        &self,
        model: &str,
        defaults: AgentModelDefaults,
    ) -> Result<AgentApprovalPolicy> {
        self.update(|policy| {
            policy.set_model_defaults(model, defaults);
            Ok(())
        })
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
            let mut generations = RULES_GENERATION.lock().unwrap_or_else(|e| e.into_inner());
            let version = generations.entry(self.directory.clone()).or_default();
            *version = version.wrapping_add(1);
            eyre::Ok(())
        };
        publish().wrap_err_with(|| format!("Saving Agent Chat approvals to {}", path.display()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::AgentRuleDefinition;
    use crate::AgentRuleState;
    use crate::CloudTerrastodonShellExpression;

    #[test]
    fn corrupt_current_catalogue_cannot_disable_active_denials() -> Result<()> {
        let directory = tempfile::tempdir()?;
        let store = AgentApprovalStore::new(directory.path().to_path_buf());
        let expression = "echo private".parse::<CloudTerrastodonShellExpression>()?;
        let stage = expression.single_stage()?;
        store.enable_shell_rules(vec![stage.exact_shell_rule(AgentApprovalRule::Deny)?])?;
        assert_eq!(
            stage.evaluate(&store.load()?)?.evaluation.effective_rule,
            AgentApprovalRule::Deny
        );
        let path = directory.path().join("approvals.json");
        let mut saved: Value = facet_json::from_slice(&fs::read(&path)?)?;
        let policy = saved.as_object_mut().unwrap();
        let records = policy
            .get_mut("catalog")
            .unwrap()
            .as_object_mut()
            .unwrap()
            .get_mut("records")
            .unwrap()
            .as_array_mut()
            .unwrap();
        // Corrupt a user-only catalogue so a missing mandatory record cannot
        // incidentally cause the failure we want to detect.
        let mut user = records.pop().unwrap();
        user.as_object_mut()
            .unwrap()
            .get_mut("current")
            .unwrap()
            .as_object_mut()
            .unwrap()
            .insert("revision", Value::from("invalid"));
        records.clear();
        records.push(user);
        let damaged = facet_json::to_string(&saved)?;
        fs::write(&path, &damaged)?;
        assert!(store.load().is_err());
        assert!(
            store
                .set(&AgentApprovalTarget::ShellTool, AgentApprovalRule::Allow)
                .is_err()
        );
        assert_eq!(fs::read_to_string(&path)?, damaged);
        Ok(())
    }

    #[test]
    fn loads_legacy_command_rules_gracefully_with_diagnostics_and_migrates_built_ins() -> Result<()>
    {
        let directory = tempfile::tempdir()?;
        let rules_file = directory
            .path()
            .join(AgentApprovalStore::COMMAND_RULES_FILE);
        fs::write(
            &rules_file,
            "rule add --command echo --exact-arguments hello --action deny\n",
        )?;
        let legacy_json = r#"{
            "rules": { "echo": "ask" },
            "settings": {
                "force_approval": true,
                "default_rules": {
                    "azure_explicit_identity": true,
                    "azure_devops_explicit_identity": true
                }
            }
        }"#;
        fs::write(directory.path().join("approvals.json"), legacy_json)?;

        let store = AgentApprovalStore::new(directory.path().to_path_buf());
        let loaded = store.load()?;
        assert!(loaded.settings.force_approval);
        assert_eq!(
            loaded.shell_rules().len(),
            ShellRuleExpression::shipped_built_ins()?.len()
        );

        let legacy_records: Vec<_> = loaded
            .rule_records()
            .iter()
            .filter(|record| {
                matches!(
                    record.current.definition,
                    AgentRuleDefinition::Legacy { .. }
                )
            })
            .collect();
        assert_eq!(legacy_records.len(), 1);
        assert_eq!(
            legacy_records[0].current.state,
            AgentRuleState::DisabledAwaitingReview
        );
        assert!(legacy_records[0].current.diagnostic.is_some());
        assert!(legacy_records[0].active().is_none());
        Ok(())
    }

    #[test]
    fn migrates_legacy_byte_limits_to_tokens() -> Result<()> {
        let directory = tempfile::tempdir()?;
        let store = AgentApprovalStore::new(directory.path().to_path_buf());
        fs::write(
            directory.path().join("approvals.json"),
            r#"{
                "settings": {
                    "max_result_bytes": 16000,
                    "unknown_context_bytes": 2048
                }
            }"#,
        )?;
        let loaded = store.load()?;
        assert_eq!(loaded.settings.max_result_tokens, 4_000);
        assert_eq!(loaded.settings.unknown_context_tokens, 512);

        fs::write(
            directory.path().join("approvals.json"),
            r#"{
                "settings": {
                    "max_result_tokens": 100,
                    "max_result_bytes": 16000
                }
            }"#,
        )?;
        assert_eq!(store.load()?.settings.max_result_tokens, 100);
        Ok(())
    }

    #[test]
    fn model_defaults_survive_reopening_and_empty_values_are_removed() -> Result<()> {
        let directory = tempfile::tempdir()?;
        let first = AgentApprovalStore::new(directory.path().to_path_buf());
        let second = AgentApprovalStore::new(directory.path().to_path_buf());
        let defaults = AgentModelDefaults {
            context_tokens: Some(8_192),
            max_result_tokens: Some(1_024),
        };
        first.set_model_defaults("qwen3", defaults)?;
        assert_eq!(second.load()?.model_defaults("qwen3"), defaults);

        first.set_model_defaults(
            "qwen3",
            AgentModelDefaults {
                context_tokens: Some(0),
                max_result_tokens: None,
            },
        )?;
        let reloaded = second.load()?;
        assert_eq!(
            reloaded.model_defaults("qwen3"),
            AgentModelDefaults::default()
        );
        assert!(reloaded.model_defaults.is_empty());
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
            settings.max_result_tokens = 8000;
            settings.force_approval = true;
        })?;
        assert!(
            second
                .review_rule(&"built-in:azure-explicit-identity".parse()?, 2, false)
                .is_err()
        );
        second.review_rule(
            &ShellRuleExpression::BUILT_IN_AS_WITHOUT_MAX_TOKENS_ID.parse()?,
            1,
            false,
        )?;
        let latest = first.load()?;
        assert_eq!(latest.settings.max_result_tokens, 8000);
        assert_eq!(
            latest.shell_rules().len(),
            ShellRuleExpression::shipped_built_ins()?.len() - 1
        );
        assert_eq!(
            latest.shell_rules()[0].id.as_str(),
            ShellRuleExpression::BUILT_IN_AZURE_EXPLICIT_IDENTITY_ID
        );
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
    fn pending_revisions_preserve_the_last_reviewed_shell_rule() -> Result<()> {
        let directory = tempfile::tempdir()?;
        let store = AgentApprovalStore::new(directory.path().to_path_buf());
        let id: AgentRuleId = "custom-echo".parse()?;
        let echo_stage: CloudTerrastodonShellExpression = "echo hi".parse()?;
        let echo_op = echo_stage.single_stage()?.operation_name.clone();
        let deny =
            ShellRuleExpression::for_operation_decision(&echo_op, None, AgentApprovalRule::Deny)?;
        let allow =
            ShellRuleExpression::for_operation_decision(&echo_op, None, AgentApprovalRule::Allow)?;

        let proposal = store.propose_shell_rule(Some(&id), deny.clone(), None)?;
        assert_eq!(
            proposal.current.state,
            AgentRuleState::DisabledAwaitingReview
        );
        assert_eq!(
            store.load()?.shell_rules().len(),
            ShellRuleExpression::shipped_built_ins()?.len()
        );

        store.review_rule(&id, proposal.current.revision, true)?;
        let loaded = store.load()?;
        assert_eq!(
            echo_stage
                .single_stage()?
                .evaluate(&loaded)?
                .evaluation
                .effective_rule,
            AgentApprovalRule::Deny
        );

        let replacement = store.propose_shell_rule(Some(&id), allow.clone(), None)?;
        assert_eq!(replacement.id, id);
        assert!(replacement.current.revision > proposal.current.revision);
        assert_eq!(
            replacement.current.state,
            AgentRuleState::DisabledAwaitingReview
        );
        assert_eq!(
            echo_stage
                .single_stage()?
                .evaluate(&store.load()?)?
                .evaluation
                .effective_rule,
            AgentApprovalRule::Deny
        );
        assert!(
            store
                .review_rule(&id, proposal.current.revision, false)
                .is_err()
        );

        store.review_rule(&id, replacement.current.revision, false)?;
        let policy = store.load()?;
        assert_eq!(
            policy.shell_rules().len(),
            ShellRuleExpression::shipped_built_ins()?.len()
        );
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
                .propose_shell_rule(Some(&reserved), allow, None)
                .unwrap_err()
                .to_string()
                .contains("reserved built-in: prefix")
        );
        Ok(())
    }
}
