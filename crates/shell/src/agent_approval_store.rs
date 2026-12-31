use crate::AgentApprovalPolicy;
use crate::AgentChatSettings;
use crate::AgentModelDefaults;
use crate::AgentPromptStore;
use crate::AgentRuleId;
use crate::AgentRuleRecord;
use crate::CommandProfileId;
use crate::NotebookStore;
use crate::RuleHistoryObserver;
use crate::ShellRuleExpression;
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
use std::sync::Arc;
use std::time::Duration;
use tempfile::NamedTempFile;

/// Stores Agent Chat approval settings and active `ct` shell rules in local configuration.
///
/// Historical decisions and usage counts live separately in
/// [`cloud_terrastodon_execution::OperationAuthorizationDecisionLog`].
#[derive(Debug, Clone)]
pub struct AgentApprovalStore {
    directory: PathBuf,
    chat_directory: PathBuf,
    notebooks: NotebookStore,
    pub(crate) history_observer: Option<Arc<dyn RuleHistoryObserver>>,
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

    pub fn app_home() -> Self {
        Self::for_demo_scope(None)
    }

    /// Select local Agent Chat settings for an unrestricted or demo account scope.
    pub fn for_demo_scope(account: Option<CloudTerrastodonAccountId>) -> Self {
        let mut chat_directory =
            cloud_terrastodon_pathing::roaming_data_directory().join("agent-chat");
        let mut directory = AppDir::Config.join("agent-chat");
        if let Some(id) = &account {
            chat_directory = chat_directory.join("demo").join(id.to_string());
            directory = directory.join("demo").join(id.to_string());
        }
        Self {
            directory,
            chat_directory: chat_directory.join("chats"),
            notebooks: NotebookStore::for_demo_scope(account),
            history_observer: None,
        }
    }

    /// Use a separate app-home directory for an embedded application or tests.
    pub fn new(directory: PathBuf) -> Self {
        Self {
            chat_directory: directory.join("chats"),
            notebooks: NotebookStore::new(directory.join("notebooks")),
            directory,
            history_observer: None,
        }
    }

    /// Attach a session-only observer to the checks initiated by this host.
    pub fn with_history_observer(mut self, observer: Arc<dyn RuleHistoryObserver>) -> Self {
        self.history_observer = Some(observer);
        self
    }

    pub fn chats(&self) -> crate::agent_chat::ChatStore {
        crate::agent_chat::ChatStore::new(self.chat_directory.clone())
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
        self.notebooks.clone()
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
        let mut policy = match fs::read(&path) {
            Ok(bytes) => {
                let context = || format!("Decoding Agent Chat approvals at {}", path.display());
                let value: Value = facet_json::from_slice(&bytes).wrap_err_with(context)?;
                match facet_json::from_slice::<AgentApprovalPolicy>(&bytes) {
                    Ok(policy) => Self::migrate_legacy_settings(policy, &value),
                    Err(error) if Self::legacy_schema(&value) => {
                        // This schema predates shell rules. Discard retired gates,
                        // preserving the settings and model defaults.
                        let mut value = value;
                        if let Some(root) = value.as_object_mut() {
                            root.remove("catalog");
                        }
                        let policy = facet_json::from_str(&facet_json::to_string(&value)?)
                            .wrap_err_with(|| {
                                format!("Decoding settings after retiring command gates: {error}")
                            })?;
                        Self::migrate_legacy_settings(policy, &value)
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
        policy.reconcile_rules()?;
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

    /// Create an independent snapshot of a profile, or a clean baseline.
    pub fn create_profile(
        &self,
        id: CommandProfileId,
        from: Option<&CommandProfileId>,
    ) -> Result<AgentApprovalPolicy> {
        self.update(|policy| policy.create_profile(id, from))
            .map(|(policy, ())| policy)
    }

    /// Change the profile followed by sessions that have not pinned a name.
    pub fn activate_profile(&self, id: &CommandProfileId) -> Result<AgentApprovalPolicy> {
        id.require_named()?;
        self.update(|policy| policy.select_profile(id))
            .map(|(policy, ())| policy)
    }

    pub fn propose_rule(
        &self,
        profile: &CommandProfileId,
        id: Option<&AgentRuleId>,
        expression: ShellRuleExpression,
        description: Option<String>,
    ) -> Result<AgentRuleRecord> {
        self.update(|policy| {
            policy
                .catalog_mut(profile)?
                .save_shell_rule(id, expression, description, false)
        })
        .map(|(_, record)| record)
    }

    /// Save a user `ct` shell rule proposal (or revision) awaiting human review.
    pub fn propose_shell_rule(
        &self,
        id: Option<&AgentRuleId>,
        expression: ShellRuleExpression,
        description: Option<String>,
    ) -> Result<AgentRuleRecord> {
        self.propose_rule(&CommandProfileId::default(), id, expression, description)
    }

    #[cfg(test)]
    pub(crate) fn enable_test_reads(&self) -> Result<AgentApprovalPolicy> {
        self.enable_shell_rules(vec![
            "if { $request | is Execution } { if { $request.read_only() | is true } { permit } }"
                .parse()?,
        ])
    }

    /// Publish `ct` shell rules the human explicitly chose to enable during pipeline review.
    pub fn enable_shell_rules(
        &self,
        rules: Vec<ShellRuleExpression>,
    ) -> Result<AgentApprovalPolicy> {
        self.publish_review_rules(&CommandProfileId::default(), rules, || Ok(()))
    }
    /// Validate the full edit against the locked catalogue, then journal before publishing.
    pub(crate) fn publish_review_rules(
        &self,
        profile: &CommandProfileId,
        rules: Vec<ShellRuleExpression>,
        journal: impl FnOnce() -> Result<()>,
    ) -> Result<AgentApprovalPolicy> {
        if rules.is_empty() {
            journal()?;
            return self.load();
        }
        self.update(|policy| {
            let mut active = policy
                .profile(profile)?
                .rules
                .iter()
                .map(|r| r.expression.clone())
                .collect::<Vec<_>>();
            let catalog = policy.catalog_mut(profile)?;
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
        self.delete_profile_rule(&CommandProfileId::default(), id, revision)
    }

    pub fn delete_profile_rule(
        &self,
        profile: &CommandProfileId,
        id: &AgentRuleId,
        revision: u32,
    ) -> Result<AgentRuleRecord> {
        self.update(|policy| policy.catalog_mut(profile)?.remove_rule(id, revision))
            .map(|(_, record)| record)
    }

    /// Apply an explicit review decision to exactly the revision the user saw.
    pub fn review_rule(
        &self,
        id: &AgentRuleId,
        revision: u32,
        enabled: bool,
    ) -> Result<AgentApprovalPolicy> {
        self.review_profile_rule(&CommandProfileId::default(), id, revision, enabled)
    }

    pub fn review_profile_rule(
        &self,
        profile: &CommandProfileId,
        id: &AgentRuleId,
        revision: u32,
        enabled: bool,
    ) -> Result<AgentApprovalPolicy> {
        self.update(|policy| policy.catalog_mut(profile)?.review(id, revision, enabled))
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

    fn update<T>(
        &self,
        update: impl FnOnce(&mut AgentApprovalPolicy) -> Result<T>,
    ) -> Result<(AgentApprovalPolicy, T)> {
        let _lock = self.lock_for_update()?;
        let mut policy = self.load_unlocked()?;
        let result = update(&mut policy)?;
        policy.refresh_rules()?;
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
            // A Windows reader can briefly deny replacement. Retry only the
            // atomic rename under this writer's lock. Replaying the update
            // could duplicate the accompanying review journal entry.
            let mut retries = 5;
            loop {
                match temporary.persist(&path) {
                    Ok(_) => break,
                    Err(error)
                        if cfg!(windows)
                            && retries > 0
                            && matches!(error.error.raw_os_error(), Some(5 | 32 | 33)) =>
                    {
                        retries -= 1;
                        temporary = error.file;
                        std::thread::sleep(Duration::from_millis(10));
                    }
                    Err(error) => return Err(error.error).wrap_err("Replacing rule profiles"),
                }
            }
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
    use crate::AgentApprovalRule;
    use crate::AgentRuleState;
    use crate::CloudTerrastodonShellExpression;

    #[cfg(windows)]
    #[test]
    fn blocked_replacement_leaves_the_previous_profile_and_generation_intact() -> Result<()> {
        use std::os::windows::fs::OpenOptionsExt;

        let directory = tempfile::tempdir()?;
        let store = AgentApprovalStore::new(directory.path().to_owned());
        let profile = CommandProfileId::new("restricted")?;
        let original = store.create_profile(profile.clone(), None)?;
        let generation = store.generation();
        let reader = OpenOptions::new()
            .read(true)
            .share_mode(1) // Allow readers but block Windows file replacement.
            .open(directory.path().join("approvals.json"))?;
        let error = store.activate_profile(&profile).unwrap_err();
        assert!(format!("{error:#}").contains("Replacing rule profiles"));
        assert_eq!(store.generation(), generation);
        assert_eq!(store.load()?, original);
        drop(reader);
        store.activate_profile(&profile)?;
        assert_eq!(store.load()?.active_profile_id(), &profile);
        assert_eq!(store.generation(), generation + 1);
        Ok(())
    }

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
                .update_settings(|settings| settings.max_result_tokens = 32)
                .is_err()
        );
        assert_eq!(fs::read_to_string(&path)?, damaged);
        Ok(())
    }

    #[test]
    fn old_gates_are_ignored_and_removed_on_next_save() -> Result<()> {
        let directory = tempfile::tempdir()?;
        let store = AgentApprovalStore::new(directory.path().into());
        let mut old: Value = facet_json::from_str(&facet_json::to_string(&store.load()?)?)?;
        let data = old.as_object_mut().unwrap();
        let mut gates = facet_value::VObject::new();
        gates.insert("echo", Value::from("allow"));
        data.insert("rules", Value::from(gates));
        fs::write(
            directory.path().join("approvals.json"),
            facet_json::to_string(&old)?,
        )?;
        let expression = "echo example".parse::<CloudTerrastodonShellExpression>()?;
        let stage = expression.single_stage()?;
        assert_eq!(
            stage.evaluate(&store.load()?)?.evaluation.effective_rule,
            AgentApprovalRule::Ask
        );
        let saved = store.update_settings(|s| s.max_result_tokens = 512)?;
        assert!(!facet_json::to_string(&saved)?.contains("\"rules\":"));
        assert_eq!(store.load()?.settings.max_result_tokens, 512);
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
    fn profiles_fork_independently_and_separate_execution_from_disclosure() -> Result<()> {
        let directory = tempfile::tempdir()?;
        let store = AgentApprovalStore::new(directory.path().into());
        let base = CommandProfileId::base();
        let fork = CommandProfileId::new("personal")?;
        let expression = "echo private".parse::<CloudTerrastodonShellExpression>()?;
        let stage = expression.single_stage()?;
        let disclosure =
            |policy: &AgentApprovalPolicy| policy.disclosure_for([stage], &Default::default());
        let execute = |policy: &AgentApprovalPolicy| {
            eyre::Ok(stage.evaluate(policy)?.evaluation.effective_rule)
        };
        let fresh = store.load()?;
        assert_eq!(execute(&fresh)?, AgentApprovalRule::Ask);
        assert_eq!(disclosure(&fresh)?, AgentApprovalRule::Ask);
        let approved = store.enable_shell_rules(vec![stage.exact_permit_rule()?])?;
        assert_eq!(execute(&approved)?, AgentApprovalRule::Allow);
        assert_eq!(disclosure(&approved)?, AgentApprovalRule::Ask);
        store.create_profile(fork.clone(), Some(&base))?;
        assert!(store.create_profile(fork.clone(), None).is_err());
        let deny_disclosure: ShellRuleExpression = format!(
            "if {{ $request | is ResultDisclosure }} {{ if {{ $request.operation | is {} }} {{ deny --reason \"no disclosure\" }} }}",
            crate::shell_token_stream::ShellTokenStream::quote_argument(&facet_json::to_string(
                &stage.operation_name
            )?),
        )
        .parse()?;
        let record = store.propose_rule(&fork, None, deny_disclosure, None)?;
        assert!(
            store
                .review_profile_rule(&base, &record.id, 1, true)
                .is_err()
        );
        store.review_profile_rule(&fork, &record.id, 1, true)?;
        assert_eq!(disclosure(&store.load()?)?, AgentApprovalRule::Ask);
        store.activate_profile(&fork)?;
        let reopened = AgentApprovalStore::new(directory.path().into()).load()?;
        assert_eq!(reopened.active_profile_id(), &fork);
        assert_eq!(execute(&reopened)?, AgentApprovalRule::Allow);
        assert_eq!(disclosure(&reopened)?, AgentApprovalRule::Deny);
        let id = &record.id;
        let deny_both: ShellRuleExpression = format!(
            "if {{ $request.operation | is {} }} {{ deny --reason \"blocked everywhere\" }}",
            crate::shell_token_stream::ShellTokenStream::quote_argument(&facet_json::to_string(
                &stage.operation_name
            )?),
        )
        .parse()?;
        store.propose_rule(&fork, Some(id), deny_both, None)?;
        assert_eq!(execute(&store.load()?)?, AgentApprovalRule::Allow);
        store.review_profile_rule(&fork, id, 2, true)?;
        assert_eq!(execute(&store.load()?)?, AgentApprovalRule::Deny);
        assert_eq!(disclosure(&store.load()?)?, AgentApprovalRule::Deny);
        store.review_profile_rule(&fork, id, 2, false)?;
        store.delete_profile_rule(&fork, id, 2)?;
        assert_eq!(execute(&store.load()?)?, AgentApprovalRule::Allow);
        assert_eq!(disclosure(&store.load()?)?, AgentApprovalRule::Ask);
        let clean = CommandProfileId::new("fresh")?;
        store.create_profile(clean.clone(), None)?;
        assert_eq!(
            execute(&store.activate_profile(&clean)?)?,
            AgentApprovalRule::Ask
        );
        Ok(())
    }

    #[test]
    fn legacy_rule_target_migrates_to_explicit_request_variant_gates() -> Result<()> {
        let directory = tempfile::tempdir()?;
        let store = AgentApprovalStore::new(directory.path().into());
        let policy = store.load()?;
        let mut raw: Value = facet_json::from_str(&facet_json::to_string(&policy)?)?;
        let records = raw
            .as_object_mut()
            .unwrap()
            .get_mut("catalog")
            .unwrap()
            .as_object_mut()
            .unwrap()
            .get_mut("records")
            .unwrap()
            .as_array_mut()
            .unwrap();
        let legacy_exec: Value = facet_json::from_str(
            r#"{
                "id": "legacy-exec",
                "current": {
                    "revision": 1,
                    "definition": {
                        "shell": {
                            "target": "execute",
                            "expression": "if { $request.read_only() | is true } { permit }"
                        }
                    },
                    "state": "enabled"
                }
            }"#,
        )?;
        let legacy_disclose: Value = facet_json::from_str(
            r#"{
                "id": "legacy-disclose",
                "current": {
                    "revision": 1,
                    "definition": {
                        "shell": {
                            "target": "disclose",
                            "expression": "deny --reason \"legacy disclose deny\""
                        }
                    },
                    "state": "enabled"
                }
            }"#,
        )?;
        records.push(legacy_exec);
        records.push(legacy_disclose);
        fs::write(
            directory.path().join("approvals.json"),
            facet_json::to_string_pretty(&raw)?,
        )?;

        let loaded = store.load()?;
        let expression = "echo hello".parse::<CloudTerrastodonShellExpression>()?;
        let stage = expression.single_stage()?;
        // Legacy Execute rule permits execution, while legacy Disclose rule denies disclosure (not execution!).
        assert_eq!(
            stage.evaluate(&loaded)?.evaluation.effective_rule,
            AgentApprovalRule::Allow
        );
        assert_eq!(
            loaded.disclosure_for([stage], &Default::default())?,
            AgentApprovalRule::Deny
        );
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
