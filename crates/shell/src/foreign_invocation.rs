use crate::AgentShellStage;
use crate::CloudTerrastodonShellExpression;
use crate::ShellStageGlobalArgs;
use crate::foreign_shape::ForeignShape;
use crate::shell_pipeline_shape::ShellPipelineShape;
use crate::shell_pipeline_stage::ShellPipelineStage;
use crate::shell_stage_command::ShellStageCommand;
use cloud_terrastodon_ctmp::Argument;
use cloud_terrastodon_ctmp::Output;
use cloud_terrastodon_execution::CanonicalOperationArguments;
use cloud_terrastodon_execution::InvocationPlan;
use cloud_terrastodon_mods::Snapshot;
use cloud_terrastodon_registry::TransitiveActionSubspaceSnapshot;
use eyre::Result;
use eyre::ensure;
use eyre::eyre;
use std::collections::BTreeMap;

/// A resolved provider call. The build key pins the complete embedded contract
/// through the executable digest, even if the selection changes during review.
pub(crate) struct ForeignInvocation {
    pub key: String,
    pub plan: InvocationPlan,
    pub output: Option<ForeignShape>,
    pub arguments: BTreeMap<String, Vec<String>>,
}

impl ForeignInvocation {
    pub(crate) fn resolve(
        snapshot: &Snapshot,
        args: &[String],
        invocation: &str,
        position: usize,
        global_args: &ShellStageGlobalArgs,
    ) -> Result<Option<ShellPipelineStage>> {
        for (build, descriptor) in snapshot.foreign() {
            let Some(mut node) = descriptor
                .commands
                .iter()
                .find(|c| c.spellings().any(|s| s == args[0]))
            else {
                continue;
            };
            let mut path = vec![node.name.clone()];
            let mut rest = &args[1..];
            while let Some(child) = rest.first().and_then(|next| node.child(next)) {
                path.push(child.name.clone());
                node = child;
                rest = &rest[1..];
            }
            if rest
                .last()
                .is_some_and(|arg| matches!(arg.as_str(), "--help" | "-h"))
                && !rest.iter().any(|arg| arg == "--")
            {
                ensure!(args[0] != "help", "help is reserved for shell discovery");
                path.insert(0, "help".to_owned());
                return CloudTerrastodonShellExpression::parse_command(path, position).map(Some);
            }
            let command = path.join(" ");
            let contract = node
                .contract
                .as_ref()
                .ok_or_else(|| eyre!("expected a registered subcommand of {command}"))?;
            let output = match &contract.output {
                Output::Unavailable => { eyre::bail!("{command} has unavailable output metadata"); }
                Output::Unit => None,
                Output::Value(name) => {
                    Some(ForeignShape::new(name.clone(), descriptor.things.clone()))
                }
            };
            let arguments = Self::bind(&node.arguments, rest)?;
            let canonical = facet_json::from_str(&facet_json::to_string(&arguments)?)?;
            let key = build.key(&descriptor.id);
            let operation_name = format!("ctmp/{}/{key}/{command}", build.manifest.provider);
            let plan = InvocationPlan::from_snapshot(TransitiveActionSubspaceSnapshot {
                operation: operation_name.clone(),
                subspace: "default".into(),
                direct_effects: contract.effects.clone(),
                children: vec![],
            });
            let mut notes = vec![format!("Provider {} · {key}", build.manifest.provider)];
            notes.extend(global_args.notes());
            let approval = AgentShellStage {
                command: command.clone(),
                operation_name,
                invocation: invocation.to_owned(),
                arguments: arguments
                    .iter()
                    .map(|(k, v)| (k.clone(), format!("{v:?}")))
                    .collect(),
                argument_shapes: vec![contract.input.clone()],
                canonical_arguments: Some(CanonicalOperationArguments::new(canonical)),
                presented_arguments: None,
                args_snapshot: None,
                will_execute: true,
                invocation_plan: Some(plan.clone()),
                notes,
                resolved_scope: None,
                needs_pipeline_input: false,
                rule_change: None,
                global_args: global_args.clone(),
            };
            return Ok(Some(ShellPipelineStage {
                args: ShellStageCommand::Foreign(Box::new(Self {
                    key,
                    plan,
                    output,
                    arguments,
                })),
                approval: Some(approval),
                position,
                command_path: command,
                global_args: global_args.clone(),
            }));
        }
        Ok(None)
    }

    fn bind(spec: &[Argument], tokens: &[String]) -> Result<BTreeMap<String, Vec<String>>> {
        let mut values = BTreeMap::<String, Vec<String>>::new();
        let mut positional = spec.iter().filter(|a| a.flags.is_empty()).peekable();
        let mut tokens = tokens.iter();
        let mut literal = false;
        while let Some(token) = tokens.next() {
            if !literal && token == "--" {
                literal = true;
                continue;
            }
            let (arg, value) = if !literal && token.starts_with('-') && token != "-" {
                let (name, inline) = token
                    .split_once('=')
                    .map_or((token.as_str(), None), |(k, v)| (k, Some(v)));
                let arg = spec
                    .iter()
                    .find(|a| a.flags.iter().any(|f| f == name))
                    .ok_or_else(|| eyre!("unknown flag {name}"))?;
                let value = if arg.counted || arg.value_type == "bool" {
                    inline.unwrap_or("true")
                } else if let Some(value) = inline {
                    value
                } else {
                    tokens
                        .next()
                        .ok_or_else(|| eyre!("missing value for {name}"))?
                        .as_str()
                };
                (arg, value)
            } else {
                let arg = *positional
                    .peek()
                    .ok_or_else(|| eyre!("unexpected positional argument"))?;
                if !arg.repeatable {
                    positional.next();
                }
                (arg, token.as_str())
            };
            ensure!(
                arg.accepted_values.is_empty() || arg.accepted_values.iter().any(|v| v == value),
                "invalid value for {}",
                arg.name
            );
            let field = values.entry(arg.name.clone()).or_default();
            ensure!(
                field.is_empty() || arg.repeatable || arg.counted,
                "duplicate argument {}",
                arg.name
            );
            field.push(value.to_owned());
        }
        for arg in spec {
            ensure!(
                !arg.required || arg.has_default || values.contains_key(&arg.name),
                "missing required argument {}",
                arg.name
            );
        }
        Ok(values)
    }

    pub fn shape(&self) -> Option<ShellPipelineShape> {
        self.output.clone().map(ShellPipelineShape::Foreign)
    }
}
