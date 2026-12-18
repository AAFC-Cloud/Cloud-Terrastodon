use crate::AgentRuleRecord;
use crate::AgentRuleState;
use crate::AgentShellCommand;
use crate::RuleCommandSelection;
use crate::RuleOutcome;
use crate::StructuredRuleDraft;
use cloud_terrastodon_execution::OperationAuthorizationArgumentMatch as Matcher;
use cloud_terrastodon_execution::OperationAuthorizationDecisionRequest as Request;
use eyre::Result;
use eyre::ensure;
use eyre::eyre;
use jiff::Timestamp;
use std::collections::BTreeMap;
use std::collections::BTreeSet;

/// A read-only candidate index. Its private, validated revisions cannot be
/// mutated independently of their operation keys. It issues no authority.
#[derive(Default)]
pub struct StructuredRuleIndex {
    rules: Vec<StructuredRuleDraft>,
    exact: BTreeMap<String, Vec<usize>>,
    wildcard: Vec<usize>,
    originals: Vec<AgentRuleRecord>,
}

impl StructuredRuleIndex {
    /// The offline exchange format accepts only the bytes emitted by Facet.
    /// A generic JSON decoder can collapse duplicate fields before validation.
    /// Verify a lossless round trip before trusting the decoded draft.
    pub fn from_canonical_json(wire: &str, originals: Vec<AgentRuleRecord>) -> Result<Self> {
        let drafts: Vec<StructuredRuleDraft> = facet_json::from_str(wire)?;
        ensure!(
            facet_json::to_string(&drafts)? == wire,
            "Noncanonical rule input (duplicate, omitted or reordered field)"
        );
        Self::compile(drafts, originals)
    }

    /// Preserve original revisions and the existing log. Expressions remain
    /// possible vetoes until equivalence is established. Never import a grant
    /// as a new permit with an unused counter.
    pub fn compile(
        drafts: Vec<StructuredRuleDraft>,
        originals: Vec<AgentRuleRecord>,
    ) -> Result<Self> {
        let mut ids = BTreeSet::new();
        for record in &originals {
            let mut checked = record.clone();
            checked.validate()?;
            ensure!(ids.insert(record.id.to_string()), "Duplicate rule ID");
            ensure!(
                checked.active() == record.active(),
                "Migration changes active policy for {}",
                record.id
            );
        }
        let mut index = Self {
            originals,
            ..Default::default()
        };
        for mut draft in drafts {
            draft.id.require_user_id()?;
            ensure!(ids.insert(draft.id.to_string()), "Duplicate rule ID");
            ensure!(draft.revision > 0, "Missing revision");
            ensure!(
                draft.interval.is_none_or(|(start, end)| start < end),
                "Invalid rule interval"
            );
            if let RuleOutcome::Deny { reason } = &draft.outcome {
                ensure!(!reason.trim().is_empty(), "Missing denial reason");
            }
            let selected = match &draft.commands {
                RuleCommandSelection::Any => vec![],
                RuleCommandSelection::Only(names) => {
                    ensure!(!names.is_empty(), "Select at least one command");
                    names
                        .iter()
                        .map(|name| AgentShellCommand::resolve(name))
                        .collect::<Result<Vec<_>>>()?
                }
            };
            let paths = match &draft.arguments {
                Matcher::Fields(fields) => {
                    ensure!(!fields.is_empty(), "Select at least one field");
                    fields.keys().map(|p| p.as_str()).collect::<Vec<_>>()
                }
                Matcher::ExceptFields { reviewed, fields } => {
                    ensure!(
                        draft.arguments.matches_arguments(Some(reviewed)),
                        "Invalid field exceptions"
                    );
                    fields.iter().map(String::as_str).collect()
                }
                Matcher::AnyArguments => vec![],
                Matcher::StructurallyEquivalent(_) => {
                    ensure!(
                        selected.len() == 1,
                        "Exact arguments require a single schema"
                    );
                    vec![]
                }
                _ => {
                    eyre::bail!("This matcher requires the original reviewed invocation");
                }
            };
            for path in paths {
                ensure!(
                    !selected.is_empty(),
                    "A field match needs known command schemas"
                );
                let segments = path.split('.').map(str::to_owned).collect::<Vec<_>>();
                let mut expected = None;
                for command in &selected {
                    let shape =
                        AgentShellCommand::argument_shape(command.registration.shape, &segments)
                            .ok_or_else(|| eyre!("Unknown field {path} on {}", command.name))?;
                    let name = cloud_terrastodon_registry::canonical_operation_name(shape);
                    ensure!(
                        expected.as_ref().is_none_or(|first| first == &name),
                        "Incompatible field {path}"
                    );
                    expected = Some(name);
                }
            }
            let i = index.rules.len();
            if selected.is_empty() {
                index.wildcard.push(i);
            } else {
                let canonical: BTreeMap<_, _> = selected
                    .iter()
                    .map(|c| (c.canonical_operation_name(), c.name.clone()))
                    .collect();
                for id in canonical.keys() {
                    index.exact.entry(id.clone()).or_default().push(i);
                }
                draft.commands = RuleCommandSelection::Only(canonical.into_values().collect());
            }
            index.rules.push(draft);
        }
        Ok(index)
    }

    pub fn originals(&self) -> &[AgentRuleRecord] {
        &self.originals
    }

    /// All active expressions have to be checked alongside the indexed candidates.
    pub fn remaining_expressions(&self) -> impl Iterator<Item = &AgentRuleRecord> {
        self.originals.iter().filter(|record| {
            record
                .active()
                .and_then(|rev| rev.definition.shell_expression())
                .is_some()
        })
    }

    pub fn candidates(&self, operation: &str) -> impl Iterator<Item = &StructuredRuleDraft> {
        self.wildcard
            .iter()
            .chain(self.exact.get(operation).into_iter().flatten())
            .map(|&i| &self.rules[i])
    }

    /// Return all matches, including overridden contributions. An unavailable
    /// operand cannot establish that a possible veto abstained.
    pub fn matching<'a>(
        &'a self,
        request: &Request,
        now: Timestamp,
    ) -> Result<Vec<&'a StructuredRuleDraft>> {
        let mut matched = Vec::new();
        for draft in self.candidates(&request.operation) {
            if draft.state != AgentRuleState::Enabled
                || !draft
                    .scope
                    .matches_for_origin(request.origin, &request.scope_context)
                || draft
                    .interval
                    .is_some_and(|(start, end)| now < start || now >= end)
            {
                continue;
            }
            ensure!(
                matches!(draft.arguments, Matcher::AnyArguments)
                    || request.canonical_arguments.is_some(),
                "Deferred until arguments are bound"
            );
            if draft.arguments.matches(request)
                && draft
                    .pipeline
                    .as_ref()
                    .is_none_or(|m| m.matches(request.pipeline_input.as_ref()))
            {
                matched.push(draft);
            }
        }
        Ok(matched)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::AgentRuleDefinition;
    use crate::AgentRuleRevision;
    use crate::CloudTerrastodonShellExpression;
    use cloud_terrastodon_execution::CanonicalOperationArguments;
    use cloud_terrastodon_execution::ExecutionOrigin;
    use cloud_terrastodon_execution::FieldProvenancePath;
    use cloud_terrastodon_execution::OperationAuthorizationScope;
    use facet_value::Value;

    fn draft(name: &str, commands: &[&str], outcome: RuleOutcome) -> Result<StructuredRuleDraft> {
        Ok(StructuredRuleDraft {
            id: name.parse()?,
            revision: 1,
            state: AgentRuleState::Enabled,
            scope: OperationAuthorizationScope::GlobalForOrigin(ExecutionOrigin::Agent),
            commands: RuleCommandSelection::Only(commands.iter().map(|s| s.to_string()).collect()),
            arguments: Matcher::AnyArguments,
            pipeline: None,
            interval: Some((Timestamp::UNIX_EPOCH, Timestamp::from_second(28800)?)),
            outcome,
        })
    }

    #[test]
    fn indexed_candidates_equal_full_scan_and_validate_every_outcome() -> Result<()> {
        for outcome in [
            RuleOutcome::Permit {
                rights: vec![],
                max_uses: std::num::NonZeroU64::new(1),
            },
            RuleOutcome::Deny {
                reason: "outside policy".into(),
            },
            RuleOutcome::RequireReview,
        ] {
            let mut any = draft("any", &[], outcome.clone())?;
            assert!(StructuredRuleIndex::compile(vec![any.clone()], vec![]).is_err());
            any.commands = RuleCommandSelection::Any;
            let one = draft("one", &["echo"], outcome.clone())?;
            let several = draft(
                "many",
                &["az rg list", "azure resource-group list", "echo"],
                outcome.clone(),
            )?;
            let mut nested = draft("nested", &["map"], outcome)?;
            nested.arguments = Matcher::Fields(BTreeMap::from([(
                FieldProvenancePath::parse("selection.parallel")?,
                Value::from(true),
            )]));
            let mut invalid = nested.clone();
            invalid.commands = several.commands.clone();
            assert!(StructuredRuleIndex::compile(vec![invalid], vec![]).is_err());
            let mut invalid = any.clone();
            invalid.interval = Some((Timestamp::UNIX_EPOCH, Timestamp::UNIX_EPOCH));
            assert!(StructuredRuleIndex::compile(vec![invalid], vec![]).is_err());
            let drafts = vec![any, one, several, nested];
            let wire = facet_json::to_string(&drafts)?;
            let restored: Vec<StructuredRuleDraft> = facet_json::from_str(&wire)?;
            assert_eq!(drafts, restored);
            if wire.contains("max_uses") {
                for bad in ["\"max_uses\":0", "\"max_uses\":2,\"max_uses\":1"] {
                    let changed = wire.replacen("\"max_uses\":1", bad, 1);
                    assert_ne!(changed, wire);
                    assert!(StructuredRuleIndex::from_canonical_json(&changed, vec![]).is_err());
                }
            }
            let index = StructuredRuleIndex::from_canonical_json(&wire, vec![])?;
            for name in ["map", "echo", "az rg list", "count"] {
                let op = AgentShellCommand::resolve(name)?.canonical_operation_name();
                let scan = drafts
                    .iter()
                    .filter(|d| match &d.commands {
                        RuleCommandSelection::Any => true,
                        RuleCommandSelection::Only(commands) => commands.iter().any(|c| {
                            AgentShellCommand::resolve(c)
                                .unwrap()
                                .canonical_operation_name()
                                == op
                        }),
                    })
                    .map(|d| d.id.clone())
                    .collect::<Vec<_>>();
                assert_eq!(
                    index
                        .candidates(&op)
                        .map(|d| d.id.clone())
                        .collect::<Vec<_>>(),
                    scan
                );
            }
            assert_eq!(index.candidates("future").count(), 1);
            let mut request = "echo test"
                .parse::<CloudTerrastodonShellExpression>()?
                .review_stages(None)?[0]
                .to_decision_request(ExecutionOrigin::Agent, Default::default());
            request.operation = AgentShellCommand::resolve("map")?.canonical_operation_name();
            for (args, count) in [
                (r#"{"selection":{"parallel":true,"other":1}}"#, 2),
                (r#"{"selection":{"parallel":null}}"#, 1),
                (r#"{"selection":{"parallel":"true"}}"#, 1),
                ("{}", 1),
            ] {
                request.canonical_arguments = Some(CanonicalOperationArguments::new(
                    facet_json::from_str(args)?,
                ));
                assert_eq!(
                    index.matching(&request, Timestamp::UNIX_EPOCH)?.len(),
                    count
                );
                assert!(
                    index
                        .matching(&request, Timestamp::from_second(28800)?)?
                        .is_empty()
                );
            }
            request.canonical_arguments = None;
            assert!(index.matching(&request, Timestamp::UNIX_EPOCH).is_err());
        }
        Ok(())
    }

    #[test]
    fn migration_keeps_unknown_expressions_and_inert_notes() -> Result<()> {
        let mut records = Vec::new();
        for (id, definition, state) in [
            (
                "note",
                AgentRuleDefinition::Legacy {
                    description: "historical evidence".into(),
                },
                AgentRuleState::Disabled,
            ),
            (
                "complex",
                AgentRuleDefinition::Shell {
                    description: None,
                    expression: "if { echo true } { deny --reason blocked }".parse()?,
                },
                AgentRuleState::Enabled,
            ),
        ] {
            let mut record = AgentRuleRecord {
                id: id.parse()?,
                current: AgentRuleRevision {
                    revision: 3,
                    definition,
                    state,
                    diagnostic: None,
                },
                previous: None,
            };
            record.validate()?;
            records.push(record);
        }
        let index = StructuredRuleIndex::compile(
            vec![],
            facet_json::from_str(&facet_json::to_string(&records)?)?,
        )?;
        assert_eq!(index.originals(), records);
        assert_eq!(
            index
                .remaining_expressions()
                .map(|r| r.id.as_str())
                .collect::<Vec<_>>(),
            ["complex"]
        );
        Ok(())
    }
}
