use crate::AgentShellCommand;
use crate::RuleDecisionScopeArg;
use crate::RuleEvaluationContext;
use crate::ShellCommandContextRequirement;
use crate::ShellContextKind;
use crate::file_path_normalization::identity;
use crate::file_path_normalization::validate_directory_root;
use crate::file_path_normalization::validate_name_prefix;
use cloud_terrastodon_app::CliOutput;
use cloud_terrastodon_execution::CloudTerrastodonExecutor;
use cloud_terrastodon_execution::ExecutionFuture;
use cloud_terrastodon_execution::Operation;
use cloud_terrastodon_execution::OperationAuthorizationArgumentMatch;
use cloud_terrastodon_execution::OperationAuthorizationDecisionResponse;
use cloud_terrastodon_execution::OperationAuthorizationPermitDetails;
use cloud_terrastodon_execution::OperationAuthorizationScope;
use cloud_terrastodon_execution::Peek;
use cloud_terrastodon_execution::ResourceCapabilityRight as Right;
use cloud_terrastodon_execution::ResourceKind;
use cloud_terrastodon_registry::ActionSubspaceSpec;
use cloud_terrastodon_registry::SingleActionSubspace;
use eyre::Report;
use eyre::Result;
use eyre::WrapErr;
use eyre::bail;
use eyre::ensure;
use eyre::eyre;
use facet::Facet;
use facet::Shape;
use jiff::Span;
use jiff::Timestamp;
use std::path::Component;
use std::path::Path;
use std::path::PathBuf;
use std::time::Duration;
use uuid::Uuid;

/// Emit an authorization permit for the evaluated request inside rule evaluation.
#[derive(Debug, Clone, Default, Facet)]
pub struct PermitCommand {
    /// Restrict this permit to read-only opens under a canonical absolute directory.
    #[facet(figue::named, default)]
    pub read_under: Option<PathBuf>,
    /// Restrict this permit to no-clobber file creation and follow-up access under a canonical absolute directory.
    #[facet(figue::named, default)]
    pub create_new_under: Option<PathBuf>,
    /// Restrict `--read-under` or `--create-new-under` permits to targets whose filename starts with this prefix.
    #[facet(figue::named, default)]
    pub name_prefix: Option<String>,
    /// Explicitly grant access to the matched chat or inventory. Ordinary command permits do not cross chat boundaries.
    #[facet(figue::named, default)]
    pub chat_access: bool,
    /// Only disclose results before this absolute UTC instant. Expired rules abstain.
    #[facet(figue::named, default)]
    pub until: Option<Timestamp>,
    /// Validity timespan for the granted permit (for example, `PT8H`, `P7D`, `8h`, or `30m`).
    #[facet(figue::named)]
    pub timespan: Option<String>,
    /// Per-execution timeout duration (for example, `30s` or `5m`).
    #[facet(figue::named)]
    pub timeout: Option<String>,
    /// Maximum number of invocations covered by this permit.
    #[facet(figue::named)]
    pub max_uses: Option<u64>,
    /// Scope boundary for this permit (`global`, `thread`, `turn`, or `tool-call`). Defaults to `global`.
    #[facet(figue::named)]
    pub scope: Option<RuleDecisionScopeArg>,
    /// Permit the operation regardless of its concrete arguments.
    #[facet(figue::named, default)]
    pub any_args: bool,
    /// Permit only invocations whose canonical arguments are structurally equivalent.
    #[facet(figue::named, default)]
    pub equivalent_args: bool,
    /// Optional human-readable note attached to the granted permit.
    #[facet(figue::named)]
    pub message: Option<String>,
}

impl PermitCommand {
    /// Validate static flag invariants without requiring a live rule-evaluation context.
    pub fn validate_flags(&self) -> Result<()> {
        ensure!(
            !(self.any_args && self.equivalent_args),
            "permit cannot combine --any-args and --equivalent-args"
        );
        ensure!(
            !(self.read_under.is_some() && self.create_new_under.is_some()),
            "permit cannot combine --read-under and --create-new-under"
        );
        if let Some(dir) = &self.read_under {
            validate_directory_root(dir, "--read-under")?;
        }
        if let Some(dir) = &self.create_new_under {
            validate_directory_root(dir, "--create-new-under")?;
        }
        if let Some(prefix) = &self.name_prefix {
            ensure!(
                self.read_under.is_some() || self.create_new_under.is_some(),
                "permit --name-prefix requires --read-under or --create-new-under"
            );
            validate_name_prefix(prefix)?;
        }
        ensure!(
            self.timespan.is_none() && self.max_uses.is_none(),
            "Stateless rules cannot enforce --timespan or --max-uses. Use review respond for persisted grants."
        );
        if let Some(timeout) = &self.timeout {
            Self::parse_timeout(timeout)?;
        }

        Ok(())
    }

    /// Parse an ISO 8601 span (such as `PT8H` or `P7D`) or shorthand duration (such as `8h` or `30m`).
    pub(crate) fn parse_timespan(raw: &str) -> Result<Span> {
        let trimmed = raw.trim();
        ensure!(!trimmed.is_empty(), "permit --timespan cannot be empty");
        let span = match trimmed.parse::<Span>() {
            Ok(span) => span,
            Err(_) => {
                let duration = humantime::parse_duration(trimmed).wrap_err_with(|| {
                    format!(
                        "invalid permit --timespan {raw:?}; expected an ISO 8601 span (such as PT8H or P7D) or duration (such as 8h, 30m, or 7d)"
                    )
                })?;
                let iso = if duration.subsec_nanos() == 0 {
                    format!("PT{}S", duration.as_secs())
                } else {
                    format!("PT{}.{:09}S", duration.as_secs(), duration.subsec_nanos())
                };
                iso.parse::<Span>().wrap_err_with(|| {
                    format!("converting permit --timespan {raw:?} to a calendar/time span")
                })?
            }
        };
        ensure!(
            !span.is_negative(),
            "permit --timespan cannot be negative: {raw:?}"
        );
        ensure!(
            !span.is_zero(),
            "permit --timespan must be greater than zero: {raw:?}"
        );
        Ok(span)
    }

    fn parse_timeout(raw: &str) -> Result<Duration> {
        let trimmed = raw.trim();
        ensure!(!trimmed.is_empty(), "permit --timeout cannot be empty");
        let duration = humantime::parse_duration(trimmed)
            .wrap_err_with(|| format!("invalid permit --timeout {raw:?}"))?;
        ensure!(
            !duration.is_zero(),
            "permit --timeout must be greater than zero: {raw:?}"
        );
        Ok(duration)
    }

    pub(crate) fn prepare(&self) -> Result<(&'static AgentShellCommand, String, bool)> {
        self.validate_flags()?;
        let command = AgentShellCommand::for_args(self)?;
        Ok((command, command.name.clone(), false))
    }

    fn matches_name_prefix(path: &Path, root: &Path, prefix: Option<&str>) -> bool {
        let Some(prefix) = prefix else {
            return true;
        };
        if path == root {
            return false;
        }
        let Some(file_name) = path.file_name().and_then(|name| name.to_str()) else {
            return false;
        };
        #[cfg(windows)]
        {
            file_name.starts_with(&prefix.to_lowercase())
        }
        #[cfg(not(windows))]
        {
            file_name.starts_with(prefix)
        }
    }

    pub(crate) fn invoke_in_rule_context(
        self,
        context: &RuleEvaluationContext,
    ) -> Result<CliOutput> {
        self.validate_flags()?;
        if let Some(until) = self.until {
            if !context.request.is_result_disclosure() || context.now >= until {
                return Ok(CliOutput::none());
            }
        }
        let resource_grants = if let Some(dir) = &self.read_under {
            // The request identity has already been canonicalized during preparation.
            // Rule evaluation itself must never perform filesystem I/O.
            let root = identity(dir)?;
            let targets = context.request.referenced_resources();
            if targets.is_empty()
                || !targets.iter().all(|target| {
                    let path = Path::new(&target.id);
                    target.kind == ResourceKind::LiveFileHandle
                        && !target.revoked
                        && target.live_handle_id.is_none()
                        && target.required_rights.contains(&Right::Read)
                        && target
                            .required_rights
                            .iter()
                            .all(|r| matches!(r, Right::Read | Right::Seek))
                        && path.starts_with(&root)
                        && !path.components().any(|part| part == Component::ParentDir)
                        && Self::matches_name_prefix(path, &root, self.name_prefix.as_deref())
                })
            {
                return Ok(CliOutput::none());
            }
            context.request.reviewed_file_grants()
        } else if let Some(dir) = &self.create_new_under {
            // The request identity has already been canonicalized during preparation.
            // Rule evaluation itself must never perform filesystem I/O.
            let root = identity(dir)?;
            let targets = context.request.referenced_resources();
            if targets.is_empty()
                || !targets.iter().all(|target| {
                    let path = Path::new(&target.id);
                    let allowed_rights = !target.required_rights.is_empty()
                        && target.required_rights.iter().all(|r| {
                            matches!(
                                r,
                                Right::Read | Right::Write | Right::CreateNew | Right::Seek
                            )
                        });
                    let stage_one_create_new = target.live_handle_id.is_none()
                        && target.required_rights.contains(&Right::CreateNew);
                    let stage_two_create_new_lease = target.rights.contains(&Right::CreateNew);
                    target.kind == ResourceKind::LiveFileHandle
                        && !target.revoked
                        && allowed_rights
                        && (stage_one_create_new || stage_two_create_new_lease)
                        && path != root
                        && path.starts_with(&root)
                        && !path.components().any(|part| part == Component::ParentDir)
                        && Self::matches_name_prefix(path, &root, self.name_prefix.as_deref())
                })
            {
                return Ok(CliOutput::none());
            }
            context.request.reviewed_file_grants()
        } else {
            Vec::new()
        };
        let grant_timespan = self
            .timespan
            .as_deref()
            .map(Self::parse_timespan)
            .transpose()?;
        let execution_timeout = self
            .timeout
            .as_deref()
            .map(Self::parse_timeout)
            .transpose()?;
        let approved_subspace_snapshot = match context.request.subspace_snapshot().cloned() {
            Some(snapshot) => snapshot,
            None if context.request.is_result_disclosure() => {
                cloud_terrastodon_registry::TransitiveActionSubspaceSnapshot {
                    operation: context.request.operation().to_owned(),
                    subspace: "disclosure".to_owned(),
                    direct_effects: Vec::new(),
                    children: Vec::new(),
                }
            }
            None => {
                bail!("permit requires a transitive action subspace snapshot on the request");
            }
        };
        let argument_match = if self.any_args {
            OperationAuthorizationArgumentMatch::AnyArguments
        } else if self.equivalent_args {
            let canonical = context
                .request
                .canonical_arguments()
                .cloned()
                .ok_or_else(|| {
                    eyre!(
                        "permit --equivalent-args requires canonicalized arguments on the request"
                    )
                })?;
            OperationAuthorizationArgumentMatch::StructurallyEquivalent(canonical)
        } else if let Some(canonical) = context.request.canonical_arguments().cloned() {
            OperationAuthorizationArgumentMatch::StructurallyEquivalent(canonical)
        } else {
            OperationAuthorizationArgumentMatch::AnyArguments
        };
        let scope = match self.scope {
            Some(scope) => scope
                .resolve_for_origin(context.request.origin(), context.request.scope_context())?,
            None => OperationAuthorizationScope::Global,
        };

        let details = OperationAuthorizationPermitDetails {
            pipeline_match: None,
            resource_grants,
            granted_by: None,
            review_tx_id: None,
            delegatable: false,
            permit_id: Uuid::new_v4(),
            operation: context.request.operation().to_owned(),
            granted_at: context.now,
            grant_timespan,
            execution_timeout,
            max_uses: self.max_uses,
            scope,
            argument_match,
            approved_subspace_snapshot,
            rule_id: context.rule_id.clone(),
            note: self.message,
        };
        if self.chat_access {
            context.grant_chat_access();
        }
        context.emit_decision(OperationAuthorizationDecisionResponse::permit(
            details.clone(),
        ))?;
        Ok(CliOutput::facet(details))
    }
}

impl Operation for PermitCommand {
    type Subspace = SingleActionSubspace;
    type Output = OperationAuthorizationPermitDetails;
    type Error = Report;

    const OPERATION_SHAPE: &'static Shape = Self::SHAPE;

    fn inspect_arguments<F, R>(&self, inspect: F) -> R
    where
        F: FnOnce(Peek<'_, '_>) -> R,
    {
        inspect(Peek::new(self))
    }

    fn subspace(&self) -> Self::Subspace {
        SingleActionSubspace::Default
    }

    fn subspace_spec(_subspace: Self::Subspace) -> ActionSubspaceSpec {
        ActionSubspaceSpec::leaf(&[])
    }

    fn validate(&self) -> Result<(), Self::Error> {
        self.validate_flags()
    }

    fn invoke<'a>(self, _executor: CloudTerrastodonExecutor) -> ExecutionFuture<'a, Self::Output>
    where
        Self: 'a,
    {
        Box::pin(async {
            bail!("permit requires the rule-evaluation context");
        })
    }
}

cloud_terrastodon_registry::register_thing!(PermitCommand);
cloud_terrastodon_registry::register_agent_command!(PermitCommand, effects = []);
crate::register_shell_command_context!(
    PermitCommand,
    ShellCommandContextRequirement::new::<PermitCommand>()
        .with_required_contexts(&[ShellContextKind::RuleEvaluation])
        .with_local_rule_evaluation(true),
);

#[cfg(test)]
mod tests {
    use super::PermitCommand;
    use crate::RuleDecisionScopeArg;
    use crate::RuleEvaluationContext;
    use cloud_terrastodon_execution::CanonicalOperationArguments;
    use cloud_terrastodon_execution::ExecutionOrigin;
    use cloud_terrastodon_execution::OperationAuthorizationArgumentMatch;
    use cloud_terrastodon_execution::OperationAuthorizationDecisionRequest;
    use cloud_terrastodon_execution::OperationAuthorizationScope;
    use cloud_terrastodon_execution::OperationAuthorizationScopeContext;
    use cloud_terrastodon_registry::Effect;
    use cloud_terrastodon_registry::TransitiveActionSubspaceSnapshot;
    use eyre::Result;
    use facet_value::value;
    use jiff::Timestamp;
    use jiff::ToSpan;
    use std::time::Duration;

    fn sample_snapshot() -> TransitiveActionSubspaceSnapshot {
        TransitiveActionSubspaceSnapshot {
            operation: "example::Operation".to_owned(),
            subspace: "default".to_owned(),
            direct_effects: vec![Effect::Read],
            children: Vec::new(),
        }
    }

    fn sample_request(with_snapshot: bool) -> OperationAuthorizationDecisionRequest {
        OperationAuthorizationDecisionRequest {
            caller: None,
            argument_provenance: Default::default(),
            pipeline_input: None,
            resources: Vec::new(),
            operation: "example::Operation".to_owned(),
            argument_shapes: vec!["example::Operation".to_owned()],
            canonical_arguments: Some(CanonicalOperationArguments::new(value!({ "name": "demo" }))),
            presented_arguments: None,
            subspace_snapshot: with_snapshot.then(sample_snapshot),
            origin: ExecutionOrigin::Agent,
            scope_context: OperationAuthorizationScopeContext::default().with_thread_id("thread-1"),
            parent_permit: None,
        }
    }

    #[test]
    fn parses_iso8601_and_shorthand_timespans_and_rejects_invalid_values() -> Result<()> {
        assert_eq!(
            PermitCommand::parse_timespan("PT8H")?.fieldwise(),
            8.hours().fieldwise()
        );
        assert_eq!(
            PermitCommand::parse_timespan("P7D")?.fieldwise(),
            7.days().fieldwise()
        );
        assert_eq!(
            PermitCommand::parse_timespan("8h")?.fieldwise(),
            8.hours().fieldwise()
        );
        assert_eq!(
            PermitCommand::parse_timespan("30m")?.fieldwise(),
            30.minutes().fieldwise()
        );
        assert_eq!(
            PermitCommand::parse_timespan("7d")?.fieldwise(),
            7.days().fieldwise()
        );

        for invalid in ["", "   ", "-PT1H", "PT0S", "0s", "not-a-span"] {
            assert!(
                PermitCommand::parse_timespan(invalid).is_err(),
                "expected {invalid:?} to fail"
            );
        }
        Ok(())
    }

    #[test]
    fn rejects_invalid_flag_combinations() {
        assert!(
            PermitCommand {
                any_args: true,
                equivalent_args: true,
                ..PermitCommand::default()
            }
            .validate_flags()
            .is_err()
        );
        assert!(
            PermitCommand {
                max_uses: Some(0),
                ..PermitCommand::default()
            }
            .validate_flags()
            .is_err()
        );
        assert!(
            PermitCommand {
                timespan: Some("8h".to_owned()),
                ..PermitCommand::default()
            }
            .validate_flags()
            .is_err()
        );
        assert!(
            PermitCommand {
                max_uses: Some(3),
                ..PermitCommand::default()
            }
            .validate_flags()
            .is_err()
        );
        assert!(
            PermitCommand {
                timeout: Some("0s".to_owned()),
                ..PermitCommand::default()
            }
            .validate_flags()
            .is_err()
        );
        let dir = std::env::temp_dir();
        assert!(
            PermitCommand {
                read_under: Some(dir.clone()),
                create_new_under: Some(dir.clone()),
                ..PermitCommand::default()
            }
            .validate_flags()
            .is_err()
        );
        assert!(
            PermitCommand {
                name_prefix: Some("cttranscript".to_owned()),
                ..PermitCommand::default()
            }
            .validate_flags()
            .is_err()
        );
        for bad_prefix in ["", ".", "..", "a/b", r"a\b", "a\0b"] {
            assert!(
                PermitCommand {
                    create_new_under: Some(dir.clone()),
                    name_prefix: Some(bad_prefix.to_owned()),
                    ..PermitCommand::default()
                }
                .validate_flags()
                .is_err(),
                "expected {bad_prefix:?} to fail validation"
            );
        }
        assert!(
            PermitCommand {
                create_new_under: Some(dir),
                name_prefix: Some("cttranscript".to_owned()),
                ..PermitCommand::default()
            }
            .validate_flags()
            .is_ok()
        );
    }

    #[test]
    fn emits_permit_with_snapshot_scope_and_argument_match() -> Result<()> {
        let now = Timestamp::UNIX_EPOCH;
        let missing_snapshot = RuleEvaluationContext::new(sample_request(false), None, now);
        assert!(
            PermitCommand::default()
                .invoke_in_rule_context(&missing_snapshot)
                .is_err()
        );

        let context =
            RuleEvaluationContext::new(sample_request(true), Some("allow-demo".to_owned()), now);
        let command = PermitCommand {
            read_under: None,
            create_new_under: None,
            name_prefix: None,
            chat_access: false,
            until: None,
            timespan: None,
            timeout: Some("30s".to_owned()),
            max_uses: None,
            scope: Some(RuleDecisionScopeArg::Thread),
            any_args: false,
            equivalent_args: false,
            message: Some("approved for test".to_owned()),
        };
        let output = command.invoke_in_rule_context(&context)?;
        assert!(output.peek_facet().is_some());

        let Some(cloud_terrastodon_execution::OperationAuthorizationDecision::Permit(details)) =
            context.decision()?
        else {
            eyre::bail!("expected emitted permit decision");
        };
        assert_eq!(details.operation, "example::Operation");
        assert_eq!(details.granted_at, now);
        assert!(details.grant_timespan.is_none());
        assert_eq!(details.execution_timeout, Some(Duration::from_secs(30)));
        assert_eq!(details.max_uses, None);
        assert_eq!(
            details.scope,
            OperationAuthorizationScope::Thread("thread-1".to_owned())
        );
        assert_eq!(
            details.argument_match,
            OperationAuthorizationArgumentMatch::StructurallyEquivalent(
                CanonicalOperationArguments::new(value!({ "name": "demo" }))
            )
        );
        assert_eq!(details.approved_subspace_snapshot, sample_snapshot());
        assert_eq!(details.rule_id.as_deref(), Some("allow-demo"));
        assert_eq!(details.note.as_deref(), Some("approved for test"));
        Ok(())
    }
}
