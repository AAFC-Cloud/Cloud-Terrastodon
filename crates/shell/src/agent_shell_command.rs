use crate::CloudTerrastodonStandaloneShellArgs;
use cloud_terrastodon_registry::AgentCommandRegistration;
use eyre::Result;
use eyre::eyre;
use facet::Facet;
use facet::Type;
use facet::UserType;
use std::sync::LazyLock;

/// An explicitly registered agent command in the reflected shell CLI.
pub struct AgentShellCommand {
    pub registration: &'static AgentCommandRegistration,
    pub name: String,
    pub aliases: Vec<String>,
    pub description: String,
}

impl AgentShellCommand {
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

    pub(crate) fn for_args<T: Facet<'static>>(_args: &T) -> Result<&'static Self> {
        Self::catalogue()
            .map_err(|error| eyre!("reflecting the agent shell commands: {error:#}"))?
            .iter()
            .find(|command| command.registration.shape == T::SHAPE)
            .ok_or_else(|| eyre!("{} is not registered for the agent shell", T::SHAPE))
    }

    fn from_shell_schema() -> Result<Vec<Self>> {
        let config = figue::builder::<CloudTerrastodonStandaloneShellArgs>()?.build();
        let mut pending = vec![(
            String::new(),
            CloudTerrastodonStandaloneShellArgs::SHAPE,
            config.schema.args(),
        )];
        let mut commands = Vec::new();
        while let Some((prefix, shape, level)) = pending.pop() {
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
                let name = format!("{prefix}{}", subcommand.cli_name());
                if let Some(registration) = AgentCommandRegistration::for_shape(shape) {
                    commands.push(Self {
                        registration,
                        name,
                        aliases: subcommand
                            .aliases()
                            .iter()
                            .map(|alias| format!("{prefix}{alias}"))
                            .collect(),
                        description: subcommand.docs().summary().unwrap_or_default().to_owned(),
                    });
                } else if subcommand.args().has_subcommands() {
                    pending.push((format!("{name} "), shape, subcommand.args()));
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
            ["azure resource-group list", "echo", "limit", "time"]
        );
        let limit = commands
            .iter()
            .find(|command| command.name == "limit")
            .unwrap();
        assert_eq!(limit.aliases, ["top"]);
        let time = commands
            .iter()
            .find(|command| command.name == "time")
            .unwrap();
        assert_eq!(time.aliases, ["date"]);
    }
}
