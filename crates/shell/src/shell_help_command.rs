use crate::AgentShellCommand;
use crate::ShellCommand;
use crate::ShellCommandArgs;
use crate::ShellStageGlobalArgs;
use crate::shell_cli_source::ShellCliSource;
use crate::shell_help_argument::ShellHelpArgument;
use cloud_terrastodon_app::RegisteredCliFamily;
use cloud_terrastodon_registry::Effect;
use eyre::Result;
use eyre::eyre;
use facet::Facet;
use figue::Schema;
use std::collections::BTreeSet;
use std::sync::LazyLock;

/// The command tree exposed by the shell, using the same schema as its parser.
#[derive(Clone, Facet)]
pub struct ShellHelpCommand {
    pub name: String,
    pub path: String,
    #[facet(default, skip_serializing_if = Vec::is_empty)]
    pub aliases: Vec<String>,
    #[facet(default, skip_serializing_if = Option::is_none)]
    pub description: Option<String>,
    #[facet(default, skip_serializing_if = Option::is_none)]
    pub details: Option<String>,
    #[facet(default, skip_serializing_if = Vec::is_empty)]
    pub arguments: Vec<ShellHelpArgument>,
    #[facet(recursive_type, default, skip_serializing_if = Vec::is_empty)]
    pub subcommands: Vec<ShellHelpCommand>,
    #[facet(default, skip_serializing_if = Vec::is_empty)]
    pub effects: Vec<Effect>,
    /// The registered default for a leaf, before applying any approval rules.
    #[facet(default, skip_serializing_if = Option::is_none)]
    pub ask_by_default: Option<bool>,
    /// Whether a leaf is available to agents in addition to the human shell.
    #[facet(default, skip_serializing_if = Option::is_none)]
    pub available_to_agent: Option<bool>,
}

impl ShellHelpCommand {
    pub(crate) fn find(path: &[String]) -> Result<&'static Self> {
        static TREE: LazyLock<Result<ShellHelpCommand>> = LazyLock::new(ShellHelpCommand::build);
        let tree = TREE
            .as_ref()
            .map_err(|error| eyre!("reflecting shell help: {error:#}"))?;
        if let Some(command) = path.iter().try_fold(tree, |command, token| {
            command
                .subcommands
                .iter()
                .find(|child| &child.name == token || child.aliases.contains(token))
        }) {
            return Ok(command);
        }
        if let Ok(leaf) = AgentShellCommand::resolve(&path.join(" "))
            && leaf.name != path.join(" ")
        {
            return Self::find(
                &leaf
                    .name
                    .split_whitespace()
                    .map(str::to_owned)
                    .collect::<Vec<_>>(),
            );
        }
        Err(eyre!("unknown shell command {:?}", path.join(" ")))
    }

    pub(crate) fn contains(&self, command_path: &str) -> bool {
        self.path.is_empty()
            || command_path == self.path
            || command_path
                .strip_prefix(self.path.as_str())
                .is_some_and(|suffix| suffix.starts_with(' '))
    }

    pub(crate) fn filter_allowed(&self, allowed: &BTreeSet<&str>) -> Option<Self> {
        let subcommands: Vec<_> = self
            .subcommands
            .iter()
            .filter_map(|child| child.filter_allowed(allowed))
            .collect();
        let is_allowed_leaf =
            self.subcommands.is_empty() && allowed.contains(self.path.as_str());
        if !is_allowed_leaf && subcommands.is_empty() {
            return None;
        }
        let mut filtered = self.clone();
        filtered.subcommands = subcommands;
        Some(filtered)
    }

    fn build() -> Result<Self> {
        let config = figue::builder::<ShellCommandArgs>()?.build();
        let mut root = Self::from_schema(&config.schema)?;
        for command in ShellCliSource::get()?.help()?.subcommands {
            if let Some(existing) = root
                .subcommands
                .iter_mut()
                .find(|existing| existing.path == command.path)
            {
                if RegisteredCliFamily::catalogue()?
                    .iter()
                    .any(|(_, family)| family.name == command.name)
                {
                    *existing = command;
                }
            } else {
                root.subcommands.push(command);
            }
        }
        root.arguments = ShellStageGlobalArgs::help_arguments()?;
        root.subcommands
            .sort_by(|left, right| left.name.cmp(&right.name));
        Ok(root)
    }

    pub(crate) fn from_schema(schema: &Schema) -> Result<Self> {
        let catalogue = AgentShellCommand::catalogue()
            .map_err(|error| eyre!("reflecting the registered shell commands: {error:#}"))?;
        let mut root = Self {
            name: "shell".to_owned(),
            path: String::new(),
            aliases: Vec::new(),
            description: Some("Cloud Terrastodon shell commands".to_owned()),
            details: None,
            arguments: Vec::new(),
            subcommands: Vec::new(),
            effects: Vec::new(),
            ask_by_default: None,
            available_to_agent: None,
        };
        let mut pending = vec![(schema.args(), &mut root)];
        while let Some((level, command)) = pending.pop() {
            command.arguments = level
                .args()
                .into_iter()
                .map(|(_, argument)| {
                    let mut flags = argument
                        .long_flag_names()
                        .map(|name| format!("--{name}"))
                        .collect::<Vec<_>>();
                    if let Some(short) = argument.kind().short() {
                        flags.push(format!("-{short}"));
                    }
                    let value = argument.value().inner_if_option();
                    ShellHelpArgument {
                        name: argument.name().to_owned(),
                        flags,
                        value_type: value.type_identifier().to_owned(),
                        label: argument.label().map(str::to_owned),
                        accepted_values: value.enum_variants().unwrap_or_default().to_vec(),
                        required: argument.required(),
                        repeatable: argument.multiple(),
                        counted: argument.kind().is_counted(),
                        has_default: argument.default().is_some(),
                        shell_default: None,
                        sensitive: false,
                        description: argument.docs().summary().map(str::to_owned),
                        details: argument.docs().details().map(str::to_owned),
                    }
                })
                .collect();

            let mut children = Vec::new();
            for subcommand in level.subcommands().values() {
                let name = subcommand.cli_name();
                let path = if command.path.is_empty() {
                    name.to_owned()
                } else {
                    format!("{} {name}", command.path)
                };
                let leaf = catalogue
                    .iter()
                    .find(|leaf| leaf.name == path || leaf.aliases.contains(&path));
                let prefix = format!("{path} ");
                if leaf.is_none()
                    && !catalogue.iter().any(|leaf| {
                        leaf.name.starts_with(&prefix)
                            || leaf.aliases.iter().any(|alias| alias.starts_with(&prefix))
                    })
                {
                    continue;
                }
                let mut aliases = subcommand.aliases().to_vec();
                aliases.extend(subcommand.short().map(|short| short.to_string()));
                aliases.extend(
                    ShellCommand::SYMBOL_ALIASES
                        .iter()
                        .filter(|(_, canonical)| *canonical == path)
                        .map(|(alias, _)| (*alias).to_owned()),
                );
                let mut effects = Vec::new();
                if let Some(leaf) = leaf {
                    for effect in leaf.registration.effects() {
                        if !effects.contains(&effect) {
                            effects.push(effect);
                        }
                    }
                }
                command.subcommands.push(Self {
                    name: name.to_owned(),
                    path,
                    aliases,
                    description: subcommand.docs().summary().map(str::to_owned),
                    details: subcommand.docs().details().map(str::to_owned),
                    arguments: Vec::new(),
                    subcommands: Vec::new(),
                    effects,
                    ask_by_default: leaf.map(|leaf| leaf.registration.ask_by_default),
                    available_to_agent: leaf.map(AgentShellCommand::is_available_to_agent),
                });
                children.push(subcommand.args());
            }
            pending.extend(children.into_iter().zip(command.subcommands.iter_mut()));
        }
        Ok(root)
    }
}
