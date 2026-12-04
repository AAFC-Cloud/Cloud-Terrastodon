use crate::AgentInvocationArguments;
use crate::AgentRuleAddArgs;
use crate::AgentRuleListArgs;
use crate::AgentRuleTestArgs;
use crate::AgentThreadRenameArgs;
use crate::CloudTerrastodonStandaloneShellArgs;
use crate::CloudTerrastodonStandaloneShellCommand;
use crate::standalone_shell_debug_cli::StandaloneShellDebugArgs;
use crate::standalone_shell_error_cli::StandaloneShellErrorArgs;
use crate::standalone_shell_for_each_cli::StandaloneShellForEachArgs;
use crate::standalone_shell_info_cli::StandaloneShellInfoArgs;
use crate::standalone_shell_set_diff_cli::StandaloneShellSetDiffArgs;
use crate::standalone_shell_trace_cli::StandaloneShellTraceArgs;
use crate::standalone_shell_variable_set_cli::StandaloneShellVariableSetArgs;
use crate::standalone_shell_variable_show_cli::StandaloneShellVariableShowArgs;
use crate::standalone_shell_warn_cli::StandaloneShellWarnArgs;
use cloud_terrastodon_auth_cli::AccountLoginAzureArgs;
use cloud_terrastodon_registry::AgentCommandRegistration;
use cloud_terrastodon_registry::Effect;
use eyre::Result;
use eyre::eyre;
use facet::Def;
use facet::Facet;
use facet::Shape;
use facet::Type;
use facet::UserType;
use facet_reflect::Peek;
use figue::ConfigValue;
use std::collections::BTreeMap;
use std::sync::LazyLock;

/// An explicitly registered agent command in the reflected shell CLI.
pub struct AgentShellCommand {
    pub registration: &'static AgentCommandRegistration,
    pub name: String,
    pub aliases: Vec<String>,
    pub description: String,
    cli_path: Vec<(String, String)>,
    argument_paths: BTreeMap<String, Vec<String>>,
    splat_argument_shapes: BTreeMap<String, &'static Shape>,
}

impl AgentShellCommand {
    /// Workspace state belongs to the human session. Iterated invocations
    /// need per-item agent approval.
    pub fn is_available_to_agent(&self) -> bool {
        ![
            StandaloneShellForEachArgs::SHAPE,
            StandaloneShellSetDiffArgs::SHAPE,
            StandaloneShellVariableShowArgs::SHAPE,
            StandaloneShellVariableSetArgs::SHAPE,
        ]
        .contains(&self.registration.shape)
    }

    pub fn is_read_only(&self) -> bool {
        self.registration
            .effects()
            .all(|effect| effect == Effect::Read)
    }

    /// Manual notebook runs can assign local variables and emit application logs.
    pub(crate) fn is_notebook_local_write(&self) -> bool {
        [
            StandaloneShellVariableSetArgs::SHAPE,
            StandaloneShellDebugArgs::SHAPE,
            StandaloneShellErrorArgs::SHAPE,
            StandaloneShellInfoArgs::SHAPE,
            StandaloneShellTraceArgs::SHAPE,
            StandaloneShellWarnArgs::SHAPE,
        ]
        .contains(&self.registration.shape)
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

    /// Find a registered command by a canonical path or a Figue alias path.
    pub fn resolve(name: &str) -> Result<&'static Self> {
        let name = name.split_whitespace().collect::<Vec<_>>().join(" ");
        Self::catalogue()
            .map_err(|error| eyre!("reflecting the agent shell commands: {error:#}"))?
            .iter()
            .find(|command| command.name == name || command.aliases.contains(&name))
            .ok_or_else(|| eyre!("unknown agent shell command {name:?}"))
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

    fn argument_shape(shape: &'static Shape, path: &[String]) -> Option<&'static Shape> {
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
        [
            AgentRuleAddArgs::SHAPE,
            AgentRuleListArgs::SHAPE,
            AgentRuleTestArgs::SHAPE,
        ]
        .contains(&self.registration.shape)
    }

    /// Whether invoking this command changes the saved approval policy.
    pub fn writes_approval_rules(&self) -> bool {
        self.registration.shape == AgentRuleAddArgs::SHAPE
    }

    /// Commands that require confirmation even when a saved rule allows them.
    pub fn requires_interactive_approval(&self) -> bool {
        self.writes_approval_rules() || self.registration.shape == AccountLoginAzureArgs::SHAPE
    }

    /// Whether invoking this command changes an open chat thread's title.
    pub fn renames_chat_thread(&self) -> bool {
        self.registration.shape == AgentThreadRenameArgs::SHAPE
    }

    /// Read Figue's explicitly supplied arguments and their typed values.
    pub(crate) fn explicit_arguments(
        &self,
        cli: &ConfigValue,
        parsed: &CloudTerrastodonStandaloneShellArgs,
    ) -> Option<(BTreeMap<String, String>, Option<AgentInvocationArguments>)> {
        let ConfigValue::Object(root) = cli else {
            return None;
        };
        let mut fields = &root.value;
        let mut typed = Some(Peek::new(parsed));
        for (field, variant) in &self.cli_path {
            let ConfigValue::Enum(command) = fields.get(field)? else {
                return None;
            };
            if &command.value.variant != variant {
                return None;
            }
            fields = &command.value.fields;
            typed = typed.and_then(|typed| {
                typed
                    .into_struct()
                    .ok()?
                    .field_by_name(field)
                    .ok()?
                    .into_enum()
                    .ok()?
                    .field(0)
                    .ok()?
            });
        }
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
        let explicit = AgentInvocationArguments::reflect(typed, fields.iter());
        Some((named, explicit))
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
        let config = figue::builder::<CloudTerrastodonStandaloneShellArgs>()?.build();
        let mut pending = vec![(
            vec![String::new()],
            Vec::new(),
            CloudTerrastodonStandaloneShellArgs::SHAPE,
            config.schema.args(),
        )];
        let mut commands = Vec::new();
        while let Some((prefixes, parent_path, shape, level)) = pending.pop() {
            let Type::User(UserType::Struct(args)) = shape.ty else {
                continue;
            };
            let Some(command_field) = args
                .fields
                .iter()
                .find(|field| field.has_attr(Some("args"), "subcommand"))
            else {
                continue;
            };
            let Type::User(UserType::Enum(command)) = command_field.shape().ty else {
                continue;
            };
            let Some(cli_field) = level.subcommand_field_name() else {
                continue;
            };

            for subcommand in level.subcommands().values() {
                let Some(variant) = command
                    .variants
                    .iter()
                    .find(|variant| variant.effective_name() == subcommand.effective_name())
                else {
                    continue;
                };
                let [payload] = variant.data.fields else {
                    continue;
                };
                let shape = payload.shape();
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
                if let Some(registration) = AgentCommandRegistration::for_shape(shape) {
                    let Some((name, aliases)) = names.split_first() else {
                        continue;
                    };
                    commands.push(Self {
                        registration,
                        name: name.clone(),
                        aliases: aliases
                            .iter()
                            .cloned()
                            .chain(
                                CloudTerrastodonStandaloneShellCommand::SYMBOL_ALIASES
                                    .iter()
                                    .filter_map(|&(alias, canonical)| {
                                        (name == canonical).then(|| alias.to_owned())
                                    }),
                            )
                            .collect(),
                        description: subcommand.docs().summary().unwrap_or_default().to_owned(),
                        cli_path,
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
                    pending.push((names, cli_path, shape, subcommand.args()));
                }
            }
        }
        commands.sort_by(|left, right| left.name.cmp(&right.name));
        Ok(commands)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn catalogue_reflects_aliases_and_requires_explicit_registration() {
        let commands = AgentShellCommand::catalogue().unwrap();
        let names = commands
            .iter()
            .map(|command| command.name.as_str())
            .collect::<Vec<_>>();
        assert_eq!(
            names,
            [
                "account list",
                "account login azure",
                "agent prompt set",
                "agent prompt show",
                "agent rule add",
                "agent rule list",
                "agent rule test",
                "agent thread rename",
                "as facet",
                "as json",
                "as rich",
                "as text",
                "as tree",
                "azure dev-ops organization show",
                "azure dev-ops work-item show",
                "azure entra group list",
                "azure entra group member list",
                "azure entra group owner list",
                "azure entra group show",
                "azure entra user lookup-address",
                "azure resource-group list",
                "azure tenant list",
                "count",
                "debug",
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
                "info",
                "is",
                "last",
                "limit",
                "lines",
                "map",
                "reverse",
                "select",
                "set-diff",
                "shape",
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
            ]
        );
        let organization_show = AgentShellCommand::resolve("az devops org show").unwrap();
        assert!(organization_show.is_available_to_agent());
        assert!(organization_show.is_read_only());
        assert!(organization_show.registration.ask_by_default);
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
}
