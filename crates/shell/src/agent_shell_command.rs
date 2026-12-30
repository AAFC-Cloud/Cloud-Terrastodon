use crate::AgentShellStage;
use crate::CloudTerrastodonShellContext;
use crate::ShapeCommand;
use crate::ShapeShowCommand;
use crate::ShellCommand;
use crate::ShellCommandArgs;
use crate::ShellCommandArgsSnapshot;
use crate::ShellCommandContextRequirement;
use crate::ShellContextKind;
use crate::ShellStageGlobalArgs;
use crate::shell_cli_route::ShellCliRoute;
use crate::shell_cli_source::ShellCliSource;
use cloud_terrastodon_app::RegisteredCliLeaf;
use cloud_terrastodon_execution::CanonicalOperationArguments;
use cloud_terrastodon_execution::InvocationPlan;
use cloud_terrastodon_execution::collect_argument_shapes;
use cloud_terrastodon_registry::AgentCommandRegistration;
use cloud_terrastodon_registry::Effect;
use cloud_terrastodon_registry::RegisteredOperation;
use cloud_terrastodon_registry::canonical_operation_name;
use eyre::Result;
use eyre::bail;
use eyre::eyre;
use facet::Def;
use facet::Facet;
use facet::Shape;
use facet::Type;
use facet::UserType;
use facet_reflect::Peek;
use figue::ConfigValue;
use figue::Schema;
use std::collections::BTreeMap;
use std::sync::LazyLock;

/// An explicitly registered agent command in the reflected shell CLI.
pub struct AgentShellCommand {
    pub registration: &'static AgentCommandRegistration,
    pub name: String,
    pub aliases: Vec<String>,
    pub description: String,
    pub(crate) cli_path: Vec<(String, String)>,
    pub(crate) native_routes: Vec<ShellCliRoute>,
    compatibility_alias: bool,
    argument_paths: BTreeMap<String, Vec<String>>,
    splat_argument_shapes: BTreeMap<String, &'static Shape>,
}

impl AgentShellCommand {
    /// Resolve ownership from the canonical path once aliases have been folded.
    /// Azure DevOps has both a nested path and a compatibility mount.
    pub fn mod_id(&self) -> &'static str {
        self.owner_of(&self.name)
    }

    fn owner_of(&self, path: &str) -> &'static str {
        let mut tokens = path.split_ascii_whitespace();
        match (tokens.next(), tokens.next()) {
            (Some("azure"), Some("dev-ops")) | (Some("azure-dev-ops"), _) => "azure-dev-ops",
            (Some("azure"), _) => "azure",
            (Some("source"), _) => "source",
            (Some("tea"), _) => "gitea",
            (Some("helix"), _) => "helix",
            (Some("ollama"), _) => "ollama",
            (Some("account"), _) => "account",
            (Some("notebook"), _) => "notebook",
            (Some("agent"), _) => "agent",
            (Some("mod"), _) => "cloud-terrastodon",
            _ if self.native_routes.is_empty() => "shell",
            _ => "cloud-terrastodon",
        }
    }

    /// Return the declarative context requirement registered for this command, if any.
    pub fn context_requirement(&self) -> Result<Option<&'static ShellCommandContextRequirement>> {
        ShellCommandContextRequirement::for_shape(self.registration.shape)
    }

    /// Whether this command's context requirement is satisfied by `context`.
    pub fn is_available_in(&self, context: &CloudTerrastodonShellContext) -> bool {
        context
            .allows_shape(self.registration.shape)
            .unwrap_or(false)
    }

    /// Verify that this command is allowed in `context`.
    pub fn require_context(&self, context: &CloudTerrastodonShellContext) -> Result<()> {
        context.require_shape(&self.name, self.registration.shape)?;
        if context.has(ShellContextKind::RuleEvaluation) && !self.is_allowed_in_rule_evaluation() {
            bail!(
                "{} is unavailable in the rule-evaluation context because it declares external effects",
                self.name,
            );
        }
        Ok(())
    }

    /// Return every registered shell command visible in `context`.
    ///
    /// When `context` includes [`ShellContextKind::RuleEvaluation`], this filters
    /// further to commands admitted by [`Self::is_allowed_in_rule_evaluation`].
    pub fn catalogue_for_context(
        context: &CloudTerrastodonShellContext,
    ) -> Result<Vec<&'static Self>> {
        let rule_evaluation = context.has(ShellContextKind::RuleEvaluation);
        let mut commands = Vec::new();
        for command in Self::catalogue()
            .map_err(|error| eyre!("reflecting the agent shell commands: {error:#}"))?
        {
            if !context.allows_shape(command.registration.shape)? {
                continue;
            }
            if rule_evaluation && !command.is_allowed_in_rule_evaluation() {
                continue;
            }
            commands.push(command);
        }
        Ok(commands)
    }

    /// Whether this command is permitted inside the isolated rule-evaluation subshell.
    ///
    /// Admits pure commands with no declared effects as well as commands explicitly
    /// opted in via [`ShellCommandContextRequirement::is_local_rule_evaluation`].
    pub fn is_allowed_in_rule_evaluation(&self) -> bool {
        if !self.is_available_in(&CloudTerrastodonShellContext::rule_evaluation()) {
            return false;
        }
        let Ok(requirement) = self.context_requirement() else {
            return false;
        };
        if requirement.is_some_and(ShellCommandContextRequirement::is_local_rule_evaluation) {
            return true;
        }
        if self.registration.effects().next().is_some() {
            return false;
        }
        match RegisteredOperation::for_shape(self.registration.shape) {
            Ok(None) => true,
            Ok(Some(operation)) => operation
                .possible_effects()
                .is_ok_and(|effects| effects.is_empty()),
            Err(_) => false,
        }
    }

    /// Workspace state belongs to the human session. Iterated invocations
    /// need per-item agent approval.
    pub fn is_available_to_agent(&self) -> bool {
        self.is_available_in(&CloudTerrastodonShellContext::agent_chat(true, true))
    }

    pub fn is_read_only(&self) -> bool {
        self.registration
            .effects()
            .all(|effect| effect == Effect::Read)
    }

    pub fn supports_read_only_invocation(&self) -> bool {
        if self.is_read_only() || self.registration.read_only_usage.is_some() {
            return true;
        }
        RegisteredOperation::for_shape(self.registration.shape)
            .ok()
            .flatten()
            .and_then(|operation| operation.has_read_only_subspace().ok())
            .unwrap_or(false)
    }

    /// Discover the registered commands and their spellings from the actual Figue schema.
    pub fn catalogue() -> Result<&'static [Self], &'static eyre::Report> {
        static CATALOGUE: LazyLock<Result<Vec<AgentShellCommand>>> =
            LazyLock::new(AgentShellCommand::from_shell_schema);
        CATALOGUE.as_deref()
    }

    pub fn display_name(&self) -> String {
        if self.aliases.is_empty() {
            self.name.clone()
        } else {
            format!("{} / {}", self.name, self.aliases.join(" / "))
        }
    }

    /// Return the canonical Facet operation name for this registered shell command.
    pub fn canonical_operation_name(&self) -> String {
        canonical_operation_name(self.registration.shape)
    }

    /// Find a registered command by a canonical path or a Figue alias path.
    pub fn resolve(name: &str) -> Result<&'static Self> {
        let name = name.split_whitespace().collect::<Vec<_>>().join(" ");
        Self::catalogue()
            .map_err(|error| eyre!("reflecting the agent shell commands: {error:#}"))?
            .iter()
            .find(|command| command.name == name || command.aliases.contains(&name))
            .ok_or_else(|| eyre!("unknown agent shell command {name:?}"))
    }

    /// Best-effort static command resolution for a raw shell expression whose
    /// argument parsing failed. Returns the first stage's resolved command
    /// alongside a conservative effect snapshot merging any other statically
    /// resolved commands in the same expression.
    pub fn resolve_failed_expression(
        expression: &str,
    ) -> Option<(
        &'static Self,
        cloud_terrastodon_registry::TransitiveActionSubspaceSnapshot,
    )> {
        let stages: Vec<&str> = expression
            .split(['|', ';'])
            .map(str::trim)
            .filter(|part| !part.is_empty())
            .collect();
        let first = Self::resolve_stage_prefix(stages.first()?)?;
        let mut effects = first.conservative_static_effects()?;
        for stage in stages.iter().skip(1) {
            if let Some(other) = Self::resolve_stage_prefix(stage) {
                let other_effects = other.conservative_static_effects()?;
                for effect in other_effects {
                    if !effects.contains(&effect) {
                        effects.push(effect);
                    }
                }
            }
        }
        Some((
            first,
            cloud_terrastodon_registry::TransitiveActionSubspaceSnapshot {
                operation: first.canonical_operation_name(),
                subspace: "default".to_owned(),
                direct_effects: effects,
                children: Vec::new(),
            },
        ))
    }

    fn resolve_stage_prefix(stage: &str) -> Option<&'static Self> {
        let mut tokens: Vec<&str> = stage
            .split_whitespace()
            .take_while(|token| {
                !token.starts_with(['-', '{', '}', '$', '>', '<', '"', '\''])
                    && !token.contains('=')
            })
            .take(6)
            .collect();
        if tokens.first().copied() == Some("ct") {
            tokens.remove(0);
        }
        for len in (1..=tokens.len()).rev() {
            let candidate = tokens[..len].join(" ");
            if let Ok(command) = Self::resolve(&candidate) {
                return Some(command);
            }
        }
        None
    }

    /// Conservative union of declared static and possible subspace effects.
    /// Returns `None` if reflection fails so callers fail closed.
    pub fn conservative_static_effects(&self) -> Option<Vec<Effect>> {
        let mut effects: Vec<Effect> = self.registration.effects().collect();
        match RegisteredOperation::for_shape(self.registration.shape) {
            Ok(Some(operation)) => {
                let possible = operation.possible_effects().ok()?;
                for effect in possible {
                    if !effects.contains(&effect) {
                        effects.push(effect);
                    }
                }
            }
            Ok(None) => {}
            Err(_) => return None,
        }
        Some(effects)
    }

    pub fn argument_names(&self) -> impl Iterator<Item = &str> {
        self.argument_paths.keys().map(String::as_str)
    }

    /// Scalar flags available for type-directed splatting, excluding sensitive arguments.
    pub(crate) fn named_argument_shapes(&self) -> impl Iterator<Item = (&str, &'static Shape)> {
        self.splat_argument_shapes
            .iter()
            .map(|(name, shape)| (name.as_str(), *shape))
    }

    pub(crate) fn argument_shape(shape: &'static Shape, path: &[String]) -> Option<&'static Shape> {
        let Some((segment, remaining)) = path.split_first() else {
            return Some(shape);
        };
        if let Def::Option(option) = shape.def {
            return Self::argument_shape(option.t(), path);
        }
        let Type::User(UserType::Struct(record)) = shape.ty else {
            return None;
        };
        record.fields.iter().find_map(|field| {
            if field.is_sensitive() {
                return None;
            }
            if field.effective_name() == segment {
                Self::argument_shape(field.shape(), remaining)
            } else if field.is_flattened() {
                // Figue exposes flattened fields at the enclosing config level.
                Self::argument_shape(field.shape(), path)
            } else {
                None
            }
        })
    }

    /// Whether this command reads, tests, or writes the shared approval policy.
    pub fn is_rule_command(&self) -> bool {
        self.context_requirement()
            .ok()
            .flatten()
            .is_some_and(ShellCommandContextRequirement::is_rule_management)
    }

    /// Whether invoking this command changes the saved approval policy.
    pub fn writes_approval_rules(&self) -> bool {
        self.context_requirement()
            .ok()
            .flatten()
            .is_some_and(ShellCommandContextRequirement::writes_approval_rules)
    }

    /// Commands that require confirmation even when a saved rule allows them.
    pub fn requires_interactive_approval(&self) -> bool {
        self.writes_approval_rules()
            || self
                .context_requirement()
                .ok()
                .flatten()
                .is_some_and(ShellCommandContextRequirement::requires_interactive_approval)
    }

    /// Whether invoking this command changes an open chat thread's title.
    pub fn renames_chat_thread(&self) -> bool {
        self.context_requirement()
            .ok()
            .flatten()
            .is_some_and(ShellCommandContextRequirement::renames_chat_thread)
    }

    /// Read Figue's explicitly supplied scalar arguments.
    pub(crate) fn explicit_arguments(
        &self,
        cli: &ConfigValue,
        path: &[(String, String)],
    ) -> Option<BTreeMap<String, String>> {
        let ConfigValue::Enum(selected) = ShellCliRoute::selected(cli, path)? else {
            return None;
        };
        let fields = &selected.value.fields;
        let named = self
            .argument_paths
            .iter()
            .filter_map(|(name, path)| {
                let (first, remaining) = path.split_first()?;
                let mut value = fields.get(first)?;
                for segment in remaining {
                    let ConfigValue::Object(object) = value else {
                        return None;
                    };
                    value = object.value.get(segment)?;
                }
                while let ConfigValue::ExplicitSome(some) = value {
                    value = &some.value;
                }
                let value = match value {
                    ConfigValue::String(value) => value.value.clone(),
                    ConfigValue::Integer(value) => value.value.to_string(),
                    ConfigValue::Float(value) => value.value.to_string(),
                    ConfigValue::Bool(value) => value.value.to_string(),
                    _ => return None,
                };
                Some((name.clone(), value))
            })
            .collect();
        Some(named)
    }

    pub(crate) fn stage(
        &self,
        invocation: String,
        arguments: BTreeMap<String, String>,
        leaf: Option<Peek<'_, 'static>>,
        invocation_plan: Option<InvocationPlan>,
        args_snapshot: Option<ShellCommandArgsSnapshot>,
    ) -> AgentShellStage {
        let canonical_arguments = leaf.and_then(|peek| {
            let json = facet_json::peek_to_string(peek).ok()?;
            let value: facet_value::Value = facet_json::from_str(&json).ok()?;
            Some(CanonicalOperationArguments::new(value))
        });
        AgentShellStage {
            attempt_id: None,
            run_as: None,
            argument_provenance: Default::default(),
            resources: Vec::new(),
            pipeline_input: None,
            required_contexts: self
                .context_requirement()
                .ok()
                .flatten()
                .map(|r| r.required_contexts().to_vec())
                .unwrap_or_default(),
            command: self.name.clone(),
            operation_name: canonical_operation_name(self.registration.shape),
            invocation,
            arguments,
            argument_shapes: collect_argument_shapes(self.registration.shape),
            canonical_arguments,
            presented_arguments: None,
            args_snapshot,
            will_execute: true,
            streams_rows: self.registration.streams_rows,
            deferred_preparation: false,
            invocation_plan,
            notes: Vec::new(),
            resolved_scope: None,
            needs_pipeline_input: false,
            rule_change: None,
            global_args: ShellStageGlobalArgs::default(),
        }
    }

    pub(crate) fn for_args<T: Facet<'static>>(_args: &T) -> Result<&'static Self> {
        Self::for_shape(T::SHAPE)
    }

    pub(crate) fn for_shape(shape: &'static Shape) -> Result<&'static Self> {
        Self::catalogue()
            .map_err(|error| eyre!("reflecting the agent shell commands: {error:#}"))?
            .iter()
            .find(|command| command.registration.shape == shape)
            .ok_or_else(|| eyre!("{} is not registered for the agent shell", shape))
    }

    fn from_shell_schema() -> Result<Vec<Self>> {
        let config = figue::builder::<ShellCommandArgs>()?.build();
        let mut commands = Self::from_schema(ShellCommandArgs::SHAPE, &config.schema)?;
        if let Some(show) = commands
            .iter_mut()
            .find(|command| command.registration.shape.is_type::<ShapeShowCommand>())
        {
            show.aliases
                .extend(ShapeCommand::SHOW_ALIASES.map(str::to_owned));
        }
        for mut leaf in ShellCliSource::get()?.commands()? {
            if RegisteredCliLeaf::for_shape(leaf.registration.shape)?.is_none() {
                continue;
            }
            let spellings: Vec<_> = std::iter::once(leaf.name.clone())
                .chain(leaf.aliases.iter().cloned())
                .collect();
            let route = ShellCliRoute {
                spellings,
                path: std::mem::take(&mut leaf.cli_path),
            };
            if let Some(existing) = commands.iter_mut().find(|existing| {
                existing
                    .registration
                    .shape
                    .is_shape(leaf.registration.shape)
            }) {
                if existing.compatibility_alias && !leaf.compatibility_alias {
                    let old_name = std::mem::replace(&mut existing.name, leaf.name.clone());
                    existing.description = leaf.description.clone();
                    existing.compatibility_alias = false;
                    if old_name != existing.name && !existing.aliases.contains(&old_name) {
                        existing.aliases.push(old_name);
                    }
                    existing.aliases.retain(|alias| alias != &existing.name);
                }
                for spelling in &route.spellings {
                    if *spelling != existing.name && !existing.aliases.contains(spelling) {
                        existing.aliases.push(spelling.clone());
                    }
                }
                existing.native_routes.push(route);
            } else {
                leaf.native_routes.push(route);
                commands.push(leaf);
            }
        }
        commands.sort_by(|left, right| left.name.cmp(&right.name));
        Ok(commands)
    }

    pub(crate) fn from_schema(root: &'static Shape, schema: &Schema) -> Result<Vec<Self>> {
        let mut pending = vec![(vec![String::new()], Vec::new(), root, schema.args(), false)];
        let mut commands = Vec::new();
        while let Some((prefixes, parent_path, shape, level, is_compatibility_alias)) =
            pending.pop()
        {
            let Some(cli_field) = level.subcommand_field_name() else {
                continue;
            };

            for subcommand in level.subcommands().values() {
                let Some(shape) = subcommand
                    .mounted_shape()
                    .or_else(|| Self::declared_payload(shape, subcommand.effective_name()))
                else {
                    continue;
                };
                let compatibility_alias = is_compatibility_alias
                    || subcommand
                        .docs()
                        .summary()
                        .is_some_and(|summary| summary.starts_with("Compatibility alias"));
                let names = prefixes
                    .iter()
                    .flat_map(|prefix| {
                        std::iter::once(subcommand.cli_name())
                            .chain(subcommand.aliases().iter().map(String::as_str))
                            .map(move |name| format!("{prefix}{name}"))
                    })
                    .collect::<Vec<_>>();
                let mut cli_path = parent_path.clone();
                cli_path.push((cli_field.to_owned(), subcommand.effective_name().to_owned()));
                if let Some(registration) = RegisteredCliLeaf::agent_review_for_shape(shape)? {
                    let Some((name, aliases)) = names.split_first() else {
                        continue;
                    };
                    let mut description =
                        subcommand.docs().summary().unwrap_or_default().to_owned();
                    if let Some(usage) = registration.read_only_usage {
                        description.push(' ');
                        description.push_str(usage);
                    } else if let Some(operation) = RegisteredOperation::for_shape(shape)? {
                        let is_always_read_only = operation
                            .possible_effects()?
                            .iter()
                            .all(|effect| *effect == Effect::Read);
                        if !is_always_read_only {
                            for line in operation.read_only_subspace_docs()? {
                                if !description.is_empty() {
                                    description.push(' ');
                                }
                                description.push_str(line);
                            }
                        }
                    }
                    commands.push(Self {
                        registration,
                        name: name.clone(),
                        aliases: aliases
                            .iter()
                            .cloned()
                            .chain(
                                ShellCommand::SYMBOL_ALIASES
                                    .iter()
                                    .copied()
                                    .filter(|&(_, canonical)| name == canonical)
                                    .map(|(alias, _)| alias.to_owned()),
                            )
                            .collect(),
                        description,
                        cli_path,
                        native_routes: Vec::new(),
                        compatibility_alias,
                        argument_paths: subcommand
                            .args()
                            .args()
                            .into_iter()
                            .filter(|(_, arg)| !arg.multiple())
                            .filter_map(|(_, arg)| {
                                Some((arg.long_name()?, arg.insertion_path().to_vec()))
                            })
                            .collect(),
                        splat_argument_shapes: subcommand
                            .args()
                            .args()
                            .into_iter()
                            .filter(|(_, arg)| !arg.multiple() && !arg.kind().is_counted())
                            .filter_map(|(_, arg)| {
                                Some((
                                    arg.long_name()?,
                                    Self::argument_shape(shape, arg.insertion_path())?,
                                ))
                            })
                            .collect(),
                    });
                } else if subcommand.args().has_subcommands() {
                    let names = names.into_iter().map(|name| format!("{name} ")).collect();
                    pending.push((
                        names,
                        cli_path,
                        shape,
                        subcommand.args(),
                        compatibility_alias,
                    ));
                }
            }
        }
        commands.sort_by(|left, right| {
            left.compatibility_alias
                .cmp(&right.compatibility_alias)
                .then_with(|| left.name.cmp(&right.name))
        });
        Ok(commands)
    }

    fn declared_payload(parent: &'static Shape, variant_name: &str) -> Option<&'static Shape> {
        let Type::User(UserType::Struct(args)) = parent.ty else {
            return None;
        };
        let field = args
            .fields
            .iter()
            .find(|field| RegisteredCliLeaf::is_subcommand_field(field))?;
        let shape = match field.shape().def {
            Def::Option(option) => option.t(),
            _ => field.shape(),
        };
        let Type::User(UserType::Enum(command)) = shape.ty else {
            return None;
        };
        let variant = command
            .variants
            .iter()
            .find(|variant| variant.effective_name() == variant_name)?;
        let [payload] = variant.data.fields else {
            return None;
        };
        Some(payload.shape())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn catalogue_reflects_aliases_and_requires_explicit_registration() {
        use std::collections::BTreeSet;

        let commands = AgentShellCommand::catalogue().unwrap();
        let echo = AgentShellCommand::resolve("echo").unwrap();
        assert_eq!(echo.mod_id(), "shell");
        assert_eq!(commands.iter().filter(|c| c.name == "echo").count(), 1);
        assert_eq!(
            AgentShellCommand::resolve("az subscription list")
                .unwrap()
                .mod_id(),
            "azure"
        );
        assert_eq!(
            AgentShellCommand::resolve("azure dev-ops project list")
                .unwrap()
                .mod_id(),
            "azure-dev-ops"
        );
        let names = commands
            .iter()
            .map(|command| command.name.as_str())
            .collect::<BTreeSet<_>>();
        assert!(
            names.len() >= 200,
            "expected shell built-ins plus the migrated Azure and Azure DevOps CLI surface, found {}",
            names.len()
        );
        for expected in [
            "account list",
            "account login azure",
            "agent prompt set",
            "agent prompt show",
            "safety history",
            "safety profile list",
            "safety profile show",
            "safety rule add",
            "safety rule convert",
            "safety rule list",
            "safety rule show",
            "safety rule template",
            "safety rule test",
            "agent chat rename",
            "as",
            "azure dev-ops build definition folder prune",
            "azure dev-ops build list",
            "azure dev-ops organization group list",
            "azure dev-ops organization group member list",
            "azure dev-ops organization group show",
            "azure dev-ops organization list",
            "azure dev-ops organization show",
            "azure dev-ops project group list",
            "azure dev-ops project group member list",
            "azure dev-ops project group show",
            "azure dev-ops project list",
            "azure dev-ops project show",
            "azure dev-ops project team list",
            "azure dev-ops project team show",
            "azure dev-ops rest",
            "azure dev-ops work-item copy",
            "azure dev-ops work-item show",
            "azure entra group list",
            "azure entra group member list",
            "azure entra group owner list",
            "azure entra group show",
            "azure entra user lookup-address",
            "azure entra user show",
            "azure resource-group list",
            "azure storage account list",
            "azure subscription list",
            "azure tenant list",
            "azure tenant show-default",
            "azure vm publisher list",
            "count",
            "debug",
            "deny",
            "echo",
            "error",
            "extend",
            "field",
            "flatten",
            "for-each",
            "from html",
            "from json",
            "from string",
            "help",
            "if",
            "info",
            "is",
            "last",
            "limit",
            "lines",
            "map",
            "permit",
            "request",
            "reverse",
            "select",
            "set-diff",
            "shape list",
            "shape show",
            "sort",
            "time",
            "tool-result list",
            "tool-result show",
            "trace",
            "unique",
            "value",
            "variable set",
            "variable show",
            "warn",
            "where",
            "where-variant",
        ] {
            assert!(
                names.contains(expected),
                "expected {expected:?} in shell catalogue"
            );
        }
        for interactive in [
            "azure resource-group browse",
            "azure role assignment create",
            "azure role definition browse",
            "azure tag for-cleanup",
            "azure vm browse",
            "azure dev-ops build definition tui",
            "azure dev-ops work-item browse",
        ] {
            assert!(
                !names.contains(interactive),
                "interactive command {interactive:?} must remain excluded from the shell catalogue"
            );
        }
        let organization_show = AgentShellCommand::resolve("az devops org show").unwrap();
        assert!(organization_show.is_available_to_agent());
        assert!(organization_show.is_read_only());
        let as_command = AgentShellCommand::resolve("as").unwrap();
        for alias in ["format", "render", "display", "to", "into"] {
            assert!(
                as_command
                    .aliases
                    .iter()
                    .any(|candidate| candidate == alias),
                "expected as alias {alias:?}, found {:?}",
                as_command.aliases
            );
            assert_eq!(AgentShellCommand::resolve(alias).unwrap().name, "as");
        }
        assert_eq!(
            AgentShellCommand::resolve("azure dev-ops group list")
                .unwrap()
                .name,
            "azure dev-ops project group list"
        );
        assert_eq!(
            AgentShellCommand::resolve("azure dev-ops group member list")
                .unwrap()
                .name,
            "azure dev-ops project group member list"
        );
        assert_eq!(
            AgentShellCommand::resolve("azure dev-ops team list")
                .unwrap()
                .name,
            "azure dev-ops project team list"
        );
        assert_eq!(
            AgentShellCommand::resolve("az do org group member list")
                .unwrap()
                .name,
            "azure dev-ops organization group member list"
        );
        let limit = commands
            .iter()
            .find(|command| command.name == "limit")
            .unwrap();
        assert_eq!(limit.aliases, ["top", "first", "take", "head"]);
        assert_eq!(AgentShellCommand::resolve("tail").unwrap().name, "last");
        let select = commands
            .iter()
            .find(|command| command.name == "select")
            .unwrap();
        assert!(select.aliases.iter().any(|alias| alias == "project"));
        assert!(select.aliases.iter().any(|alias| alias == "get"));
        assert_eq!(AgentShellCommand::resolve("%").unwrap().name, "map");
        assert_eq!(AgentShellCommand::resolve("?").unwrap().name, "where");
        assert_eq!(AgentShellCommand::resolve("by").unwrap().name, "sort");
        assert_eq!(AgentShellCommand::resolve("rev").unwrap().name, "reverse");
        assert_eq!(
            AgentShellCommand::resolve("distinct").unwrap().name,
            "unique"
        );
        let time = commands
            .iter()
            .find(|command| command.name == "time")
            .unwrap();
        assert_eq!(time.aliases, ["date"]);
    }

    #[test]
    fn context_enumeration_filters_agent_chat_notebook_terminal_and_rule_evaluation() -> Result<()>
    {
        use std::collections::BTreeSet;

        let names_for = |context: &CloudTerrastodonShellContext| -> Result<BTreeSet<&'static str>> {
            Ok(AgentShellCommand::catalogue_for_context(context)?
                .into_iter()
                .map(|command| command.name.as_str())
                .collect())
        };

        let notebook = names_for(&CloudTerrastodonShellContext::notebook())?;
        let terminal = names_for(&CloudTerrastodonShellContext::terminal())?;
        let agent_no_thread = names_for(&CloudTerrastodonShellContext::agent_chat(false, false))?;
        let agent_normal = names_for(&CloudTerrastodonShellContext::agent_chat(true, false))?;
        let agent_refinement = names_for(&CloudTerrastodonShellContext::agent_chat(true, true))?;
        let rule_eval_context = CloudTerrastodonShellContext::rule_evaluation();
        let rule_evaluation = names_for(&rule_eval_context)?;

        assert!(notebook.is_subset(&terminal));
        assert!(terminal.contains("agent window capture"));
        assert!(!agent_normal.contains("agent window capture"));
        assert!(agent_normal.contains("repo set"));
        assert!(agent_normal.contains("agent window navigate"));
        for workspace_command in [
            "for-each",
            "pick",
            "set-diff",
            "variable set",
            "variable show",
            "safety history",
            "safety profile list",
            "safety profile show",
            "safety rule add",
            "safety rule convert",
            "safety rule list",
            "safety rule show",
            "safety rule template",
            "safety rule test",
            "agent chat rename",
            "account login azure",
            "debug",
            "echo",
        ] {
            assert!(
                notebook.contains(workspace_command),
                "expected {workspace_command:?} in notebook context"
            );
        }

        assert_eq!(
            notebook
                .difference(&agent_normal)
                .copied()
                .collect::<Vec<_>>(),
            [
                "for-each",
                "pick",
                "safety history",
                "safety profile list",
                "safety profile show",
                "safety rule add",
                "safety rule convert",
                "safety rule list",
                "safety rule show",
                "safety rule template",
                "safety rule test",
                "scope pop",
                "scope push",
                "set-diff",
                "variable set",
                "variable show",
                "variable unset",
            ]
        );
        assert!(agent_normal.contains("agent chat rename"));
        assert!(agent_normal.contains("account login azure"));
        assert!(agent_normal.contains("echo"));
        for command in ["chars", "substring"] {
            assert!(notebook.contains(command));
            assert!(agent_normal.contains(command));
            assert!(rule_evaluation.contains(command));
        }

        assert_eq!(
            agent_normal
                .difference(&agent_no_thread)
                .copied()
                .collect::<Vec<_>>(),
            [
                "agent chat delete",
                "agent chat rename",
                "notebook cancel",
                "notebook cell add",
                "notebook cell cancel",
                "notebook cell list",
                "notebook cell move",
                "notebook cell output show",
                "notebook cell remove",
                "notebook cell run",
                "notebook cell show",
                "notebook cell start",
                "notebook cell update",
                "notebook cell wait",
                "notebook continue",
                "notebook create",
                "notebook delete",
                "notebook event watch",
                "notebook list",
                "notebook pause",
                "notebook run-all",
                "notebook show",
                "notebook start",
                "notebook status",
                "notebook stop",
                "notebook wait",
            ]
        );

        assert_eq!(
            agent_refinement
                .difference(&agent_normal)
                .copied()
                .collect::<Vec<_>>(),
            [
                "safety history",
                "safety profile list",
                "safety profile show",
                "safety rule add",
                "safety rule convert",
                "safety rule list",
                "safety rule show",
                "safety rule template",
                "safety rule test"
            ]
        );
        assert_eq!(
            notebook
                .difference(&agent_refinement)
                .copied()
                .collect::<Vec<_>>(),
            [
                "for-each",
                "pick",
                "scope pop",
                "scope push",
                "set-diff",
                "variable set",
                "variable show",
                "variable unset"
            ]
        );

        let all = AgentShellCommand::catalogue().unwrap();
        for command in all {
            assert_eq!(
                command.is_available_to_agent(),
                agent_refinement.contains(command.name.as_str()),
                "mismatch for {}",
                command.name
            );
        }

        for expected_allowed in [
            "as",
            "count",
            "deny",
            "echo",
            "extend",
            "field",
            "flatten",
            "from html",
            "from json",
            "from string",
            "help",
            "if",
            "is",
            "last",
            "limit",
            "lines",
            "map",
            "permit",
            "request",
            "reverse",
            "select",
            "shape list",
            "shape show",
            "sort",
            "unique",
            "value",
            "variable set",
            "variable show",
            "where",
            "where-variant",
        ] {
            assert!(
                rule_evaluation.contains(expected_allowed),
                "expected {expected_allowed:?} in rule-evaluation context"
            );
        }
        for expected_blocked in [
            "account list",
            "account login azure",
            "agent prompt set",
            "agent prompt show",
            "safety history",
            "safety profile list",
            "safety profile show",
            "safety rule add",
            "safety rule convert",
            "safety rule list",
            "safety rule show",
            "safety rule template",
            "safety rule test",
            "agent chat rename",
            "azure entra group list",
            "azure tenant list",
            "debug",
            "error",
            "for-each",
            "info",
            "pick",
            "set-diff",
            "time",
            "tool-result list",
            "tool-result show",
            "trace",
            "warn",
        ] {
            assert!(
                !rule_evaluation.contains(expected_blocked),
                "unexpected {expected_blocked:?} in rule-evaluation context"
            );
        }
        for command in all {
            let allowed = rule_evaluation.contains(command.name.as_str());
            assert_eq!(command.is_allowed_in_rule_evaluation(), allowed);
            assert_eq!(command.require_context(&rule_eval_context).is_ok(), allowed);
            if allowed {
                let local_opt_in = command
                    .context_requirement()?
                    .is_some_and(ShellCommandContextRequirement::is_local_rule_evaluation);
                if !local_opt_in {
                    assert!(
                        command.registration.effects().next().is_none(),
                        "non-local rule-evaluation command {} declared effects",
                        command.name
                    );
                }
            }
        }
        Ok(())
    }

    #[test]
    fn context_contracts_drive_policy_predicates_and_diagnostics() -> Result<()> {
        let all = AgentShellCommand::catalogue().unwrap();
        let matching = |predicate: fn(&AgentShellCommand) -> bool| -> Vec<&'static str> {
            all.iter()
                .filter(|command| predicate(command))
                .map(|command| command.name.as_str())
                .collect()
        };

        assert_eq!(
            matching(AgentShellCommand::is_rule_command),
            [
                "safety history",
                "safety profile list",
                "safety profile show",
                "safety rule add",
                "safety rule convert",
                "safety rule list",
                "safety rule show",
                "safety rule template",
                "safety rule test"
            ]
        );
        assert_eq!(
            matching(AgentShellCommand::writes_approval_rules),
            ["safety rule add"]
        );
        assert_eq!(
            matching(AgentShellCommand::requires_interactive_approval),
            ["account login azure", "safety rule add"]
        );
        assert_eq!(
            matching(AgentShellCommand::renames_chat_thread),
            ["agent chat rename"]
        );

        let for_each = AgentShellCommand::resolve("for-each")?;
        let error = for_each
            .require_context(&CloudTerrastodonShellContext::agent_chat(true, true))
            .unwrap_err()
            .to_string();
        assert!(error.contains("for-each"), "{error}");
        assert!(error.contains("shell-workspace"), "{error}");

        let rule_add = AgentShellCommand::resolve("safety rule add")?;
        let error = rule_add
            .require_context(&CloudTerrastodonShellContext::agent_chat(true, false))
            .unwrap_err()
            .to_string();
        assert!(error.contains("safety rule add"), "{error}");
        assert!(error.contains("rule-refinement"), "{error}");

        let thread_rename = AgentShellCommand::resolve("agent chat rename")?;
        let error = thread_rename
            .require_context(&CloudTerrastodonShellContext::agent_chat(false, false))
            .unwrap_err()
            .to_string();
        assert!(error.contains("agent chat rename"), "{error}");
        assert!(error.contains("agent-chat-thread"), "{error}");

        let tenant_list = AgentShellCommand::resolve("azure tenant list")?;
        let error = tenant_list
            .require_context(&CloudTerrastodonShellContext::rule_evaluation())
            .unwrap_err()
            .to_string();
        assert!(error.contains("azure tenant list"), "{error}");
        assert!(error.contains("rule-evaluation"), "{error}");

        let requirement = for_each
            .context_requirement()?
            .expect("for-each should declare a context requirement");
        let supports_error = CloudTerrastodonShellContext::agent_chat(false, false)
            .supports(requirement)
            .unwrap_err()
            .to_string();
        assert!(
            supports_error.contains("ForEachCommand"),
            "{supports_error}"
        );
        assert!(
            supports_error.contains("shell-workspace"),
            "{supports_error}"
        );
        assert!(
            CloudTerrastodonShellContext::notebook()
                .supports(requirement)
                .is_ok()
        );
        Ok(())
    }
}
