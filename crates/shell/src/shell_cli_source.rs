use crate::AgentShellCommand;
use crate::ShellCommandArgs;
use crate::ShellCommandArgsSnapshot;
use crate::ShellStageGlobalArgs;
use crate::shell_cli_route::ShellCliRoute;
use crate::shell_help_command::ShellHelpCommand;
use crate::shell_pipeline_stage::ShellPipelineStage;
use crate::shell_stage_command::ShellStageCommand;
use cloud_terrastodon_app::RegisteredCliFamily;
use cloud_terrastodon_app::RegisteredCliLeaf;
use eyre::Result;
use eyre::ensure;
use eyre::eyre;
use facet::Facet;
use figue::ConfigValue;
use figue::Schema;
use linkme::distributed_slice;

/// The composing application's Figue root, supplied without a dependency on its crate.
pub struct ShellCliSource {
    pub(crate) native_help: Option<fn(&str) -> Option<String>>,
    catalogue: fn() -> Result<Vec<AgentShellCommand>>,
    help: fn() -> Result<ShellHelpCommand>,
    schema: fn() -> Result<Schema>,
    #[allow(
        clippy::type_complexity,
        reason = "Bind the selected Figue route to one parsed pipeline stage."
    )]
    parse: fn(
        &AgentShellCommand,
        &ShellCliRoute,
        &[String],
        usize,
        usize,
        String,
    ) -> Result<ShellPipelineStage>,
}

impl ShellCliSource {
    pub const fn of<T: Facet<'static>>() -> Self {
        Self {
            native_help: None,
            catalogue: || {
                let mut config = figue::builder::<T>()?.build();
                RegisteredCliFamily::mount(&mut config.schema)?;
                AgentShellCommand::from_schema(T::SHAPE, &config.schema)
            },
            help: || {
                let mut config = figue::builder::<T>()?.build();
                RegisteredCliFamily::mount(&mut config.schema)?;
                ShellHelpCommand::from_schema(&config.schema)
            },
            schema: || {
                let mut config = figue::builder::<T>()?.build();
                RegisteredCliFamily::mount(&mut config.schema)?;
                Ok(config.schema)
            },
            parse: Self::parse_stage::<T>,
        }
    }

    /// Use the application's mounted Figue parser for leaf command documentation.
    pub const fn with_native_help(mut self, render: fn(&str) -> Option<String>) -> Self {
        self.native_help = Some(render);
        self
    }

    pub(crate) fn get() -> Result<&'static Self> {
        static EMBEDDED: ShellCliSource = ShellCliSource::of::<ShellCommandArgs>();
        match &SHELL_CLI_SOURCES[..] {
            [] => Ok(&EMBEDDED),
            [source] => Ok(source),
            _ => Err(eyre!(
                "multiple application CLI schemas were registered for the shell"
            )),
        }
    }

    pub(crate) fn embedded_schema() -> Result<&'static Schema> {
        static EMBEDDED: std::sync::LazyLock<Result<Schema>> = std::sync::LazyLock::new(|| {
            let mut config = figue::builder::<ShellCommandArgs>()?.build();
            RegisteredCliFamily::mount(&mut config.schema)?;
            Ok(config.schema)
        });
        EMBEDDED.as_ref().map_err(|error| eyre!("{error:#}"))
    }

    pub(crate) fn commands(&self) -> Result<Vec<AgentShellCommand>> {
        (self.catalogue)()
    }

    pub(crate) fn help(&self) -> Result<ShellHelpCommand> {
        (self.help)()
    }

    pub(crate) fn schema(&self) -> Result<&'static Schema> {
        static APPLICATION: std::sync::LazyLock<Result<Schema>> = std::sync::LazyLock::new(|| {
            let source = ShellCliSource::get()?;
            (source.schema)()
        });
        APPLICATION.as_ref().map_err(|error| eyre!("{error:#}"))
    }

    pub(crate) fn parse(
        &self,
        command: &AgentShellCommand,
        route: &ShellCliRoute,
        args: &[String],
        path_len: usize,
        position: usize,
        invocation: String,
    ) -> Result<ShellPipelineStage> {
        (self.parse)(command, route, args, path_len, position, invocation)
    }

    fn parse_stage<T: Facet<'static>>(
        command: &AgentShellCommand,
        route: &ShellCliRoute,
        args: &[String],
        path_len: usize,
        position: usize,
        invocation: String,
    ) -> Result<ShellPipelineStage> {
        let mut config = figue::builder::<T>()?
            .cli(|cli| cli.args(args.iter().map(String::as_str)).strict())
            .build();
        RegisteredCliFamily::mount(&mut config.schema)?;
        let registration = RegisteredCliLeaf::for_shape(command.registration.shape)?
            .ok_or_else(|| eyre!("{} has no shared CLI implementation", command.name))?;
        let parsed = figue::Driver::new(config)
            .run_with(|value| match ShellCliRoute::selected(value, &route.path) {
                Some(selected) => registration.decode_selected(value, selected),
                None => Ok(None),
            })
            .into_result()?;
        let argument_provenance = cloud_terrastodon_app::figue_field_provenance(&parsed)?;
        let cli = parsed
            .report
            .layers
            .cli
            .value
            .as_ref()
            .ok_or_else(|| eyre!("Figue did not report the supplied command arguments"))?;
        if let ConfigValue::Object(root) = cli
            && let Some((field, _)) = route.path.first()
        {
            ensure!(
                root.value.keys().all(|key| key == field),
                "global application arguments belong to the CLI host; use shell pipeline commands to control shell output"
            );
        }
        let leaf = parsed
            .value
            .ok_or_else(|| eyre!("Figue selected a different command from the shell route"))?;
        let arguments = command
            .explicit_arguments(cli, &route.path)
            .ok_or_else(|| eyre!("Figue selected a different command from the shell route"))?;
        let approval = command.stage(
            invocation,
            arguments,
            Some(leaf.as_ref().peek()),
            leaf.invocation_plan(),
            leaf.args_output().map(ShellCommandArgsSnapshot::new),
        );
        let mut approval = approval;
        approval.argument_provenance = argument_provenance;
        Ok(ShellPipelineStage::parsed(
            ShellStageCommand::Registered(leaf),
            Some(approval),
            position,
            args[..path_len].join(" "),
            ShellStageGlobalArgs::default(),
        ))
    }
}

#[distributed_slice]
pub static SHELL_CLI_SOURCES: [ShellCliSource];
