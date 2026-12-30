use super::*;
use facet::Facet;

/// A public root owned by the consuming application, deliberately without Debug.
#[derive(Facet)]
struct ConsumerCli {
    #[facet(flatten)]
    global: GlobalArgs,
    #[facet(figue::subcommand)]
    command: Command,
}

#[derive(Facet)]
#[repr(u8)]
enum Command {
    /// Inspect a local value.
    Inspect(Inspect),
}

#[derive(Facet)]
struct Inspect {
    /// The value to inspect, with a description
    /// continued on the next source line.
    #[facet(figue::positional)]
    value: String,
}

impl ApplicationCli for ConsumerCli {
    fn global_args(&self) -> &GlobalArgs {
        &self.global
    }
}

fn app() -> App {
    App::new("consumer-example", "1.2.3")
}

#[test]
fn consumer_owns_root_and_subcommands_without_debug() {
    let cli = app()
        .parse_from::<ConsumerCli>(["inspect", "hello", "--debug", "--log-level", "warn"])
        .into_result()
        .unwrap()
        .get_silent();
    assert!(cli.global.debug);
    assert_eq!(cli.global.log_filter, "warn");
    let Command::Inspect(inspect) = cli.command;
    assert_eq!(inspect.value, "hello");
}

#[test]
fn shared_defaults_match_explicit_construction() {
    let cli = app()
        .parse_from::<ConsumerCli>(["inspect", "hello"])
        .into_result()
        .unwrap()
        .get_silent();
    let defaults = GlobalArgs::default();
    assert_eq!(cli.global.debug, defaults.debug);
    assert_eq!(cli.global.log_filter, defaults.log_filter);
    assert_eq!(cli.global.log_file_filter, defaults.log_file_filter);
    assert_eq!(cli.global.log_file, defaults.log_file);
    assert_eq!(cli.global.output_format, defaults.output_format);
}

#[test]
fn help_inherits_shared_flags_and_complete_prose() {
    for args in [vec!["--help"], vec!["inspect", "--help"]] {
        let figue::DriverError::Help { text, .. } =
            app().parse_from::<ConsumerCli>(args).unwrap_err()
        else {
            panic!("expected help");
        };
        for flag in [
            "--[no-]debug",
            "--log-filter <DIRECTIVE>",
            "--log-file-filter <DIRECTIVE>",
            "--log-file <FILE|DIR>",
            "--output-format <FORMAT>",
            "--[no-]help",
            "--[no-]version",
            "--[no-]html-help",
            "--completions",
            "--export-jsonschemas",
        ] {
            assert_eq!(text.matches(flag).count(), 1, "{text}");
        }
        assert!(text.starts_with("consumer-example"), "{text}");
        assert!(!text.contains("AAFC-Cloud/Cloud-Terrastodon"), "{text}");
        let prose = text.split_whitespace().collect::<Vec<_>>().join(" ");
        assert!(
            prose.contains("If omitted, the regular log filter is also used for the file output"),
            "{text}"
        );
        assert!(!text.contains("--auth-source"));
    }
}

#[test]
fn output_format_parses_before_and_after_consumer_subcommands() {
    for format in ["text", "ansi", "json", "facet-pretty", "auto"] {
        for flag in ["--output-format", "--output"] {
            for args in [
                vec![flag, format, "inspect", "hello"],
                vec!["inspect", "hello", flag, format],
            ] {
                let cli = app()
                    .parse_from::<ConsumerCli>(args)
                    .into_result()
                    .unwrap()
                    .get_silent();
                assert_eq!(
                    cli.global.output_format,
                    Some(match format {
                        "text" => OutputFormat::Text,
                        "ansi" => OutputFormat::Ansi,
                        "json" => OutputFormat::Json,
                        "facet-pretty" => OutputFormat::FacetPretty,
                        "auto" => OutputFormat::Auto,
                        _ => unreachable!(),
                    })
                );
            }
        }
    }
    assert!(
        app()
            .parse_from::<ConsumerCli>(["inspect", "hello", "--output-format", "yaml"])
            .is_err()
    );
}

#[test]
fn caller_version_and_source_identity_are_used() {
    let figue::DriverError::Version { text } =
        app().parse_from::<ConsumerCli>(["--version"]).unwrap_err()
    else {
        panic!("expected version");
    };
    assert!(text.contains("consumer-example 1.2.3"), "{text}");
    let app = app().implementation_github("example/consumer", "abcdef");
    let figue::DriverError::Help { text, .. } = app
        .parse_from::<ConsumerCli>(["inspect", "--help"])
        .unwrap_err()
    else {
        panic!("expected help");
    };
    assert!(
        text.contains("https://github.com/example/consumer/blob/abcdef/"),
        "{text}"
    );
}

#[test]
fn parse_errors_are_non_exiting_and_do_not_prevent_another_parse() {
    assert!(
        app()
            .parse_from::<ConsumerCli>(["inspect", "value", "--unknown"])
            .is_err()
    );
    assert!(
        app()
            .parse_from::<ConsumerCli>(["inspect", "value"])
            .is_ok()
    );
}

#[test]
fn invalid_schema_returns_typed_builder_error() {
    #[derive(Facet)]
    struct Invalid {
        global: GlobalArgs,
    }
    impl ApplicationCli for Invalid {
        fn global_args(&self) -> &GlobalArgs {
            &self.global
        }
    }
    assert!(matches!(
        app()
            .parse_from::<Invalid>(Vec::<String>::new())
            .unwrap_err(),
        figue::DriverError::Builder { .. }
    ));
}

#[test]
fn nested_runtime_is_rejected_without_invoking_handler() {
    let runtime = tokio::runtime::Builder::new_current_thread()
        .build()
        .unwrap();
    runtime.block_on(async {
        let cli = app()
            .parse_from::<ConsumerCli>(["inspect", "value"])
            .into_result()
            .unwrap()
            .get_silent();
        let error = app()
            .run_parsed(cli, |_, _| async { panic!("must not invoke") })
            .unwrap_err();
        assert!(error.to_string().contains("outside a Tokio runtime"));
    });
}

#[derive(Facet)]
struct ShapeProbeCli {
    #[facet(flatten)]
    global: GlobalArgs,
    #[facet(figue::subcommand)]
    command: ShapeProbeCommand,
}

#[derive(Facet)]
#[repr(u8)]
#[allow(dead_code, reason = "Only the reflected CLI schema is exercised")]
enum ShapeProbeCommand {
    /// Produce a typed report.
    Report(ShapeProbeReportArgs),
    /// Perform an effect without structured output.
    VoidOp(ShapeProbeVoidArgs),
}

#[derive(Clone, Facet)]
struct ShapeProbeReportArgs {
    /// Required target that must not block `--shape`.
    #[facet(figue::positional)]
    target: String,
}

#[derive(Clone, Facet)]
struct ShapeProbeVoidArgs {}

/// Nested detail record used to verify `--shape=<DEPTH>` expansion.
#[derive(Facet)]
#[allow(dead_code, reason = "Only the reflected output shape is exercised")]
struct AppShapeTestDetail {
    code: u32,
    note: String,
}

/// Top-level report returned by `ShapeProbeReportArgs`.
#[derive(Facet)]
#[allow(dead_code, reason = "Only the reflected output shape is exercised")]
struct AppShapeTestReport {
    title: String,
    detail: AppShapeTestDetail,
}

impl ApplicationCli for ShapeProbeCli {
    fn global_args(&self) -> &GlobalArgs {
        &self.global
    }
}

impl cloud_terrastodon_execution::Operation for ShapeProbeReportArgs {
    type Subspace = cloud_terrastodon_registry::SingleActionSubspace;
    type Output = Vec<AppShapeTestReport>;
    type Error = eyre::Report;

    const OPERATION_SHAPE: &'static facet::Shape = Self::SHAPE;

    fn inspect_arguments<F, R>(&self, inspect: F) -> R
    where
        F: FnOnce(facet_reflect::Peek<'_, '_>) -> R,
    {
        inspect(facet_reflect::Peek::new(self))
    }

    fn subspace(&self) -> Self::Subspace {
        cloud_terrastodon_registry::SingleActionSubspace::Default
    }

    fn subspace_spec(_subspace: Self::Subspace) -> cloud_terrastodon_registry::ActionSubspaceSpec {
        cloud_terrastodon_registry::ActionSubspaceSpec::new(
            &[cloud_terrastodon_registry::Effect::Read],
            [],
        )
    }

    fn invoke<'a>(
        self,
        _executor: cloud_terrastodon_execution::CloudTerrastodonExecutor,
    ) -> cloud_terrastodon_execution::ExecutionFuture<'a, Self::Output>
    where
        Self: 'a,
    {
        Box::pin(async { Err(eyre::eyre!("shape probe must never execute")) })
    }
}

impl cloud_terrastodon_execution::Operation for ShapeProbeVoidArgs {
    type Subspace = cloud_terrastodon_registry::SingleActionSubspace;
    type Output = ();
    type Error = eyre::Report;

    const OPERATION_SHAPE: &'static facet::Shape = Self::SHAPE;

    fn inspect_arguments<F, R>(&self, inspect: F) -> R
    where
        F: FnOnce(facet_reflect::Peek<'_, '_>) -> R,
    {
        inspect(facet_reflect::Peek::new(self))
    }

    fn subspace(&self) -> Self::Subspace {
        cloud_terrastodon_registry::SingleActionSubspace::Default
    }

    fn subspace_spec(_subspace: Self::Subspace) -> cloud_terrastodon_registry::ActionSubspaceSpec {
        cloud_terrastodon_registry::ActionSubspaceSpec::new(
            &[cloud_terrastodon_registry::Effect::Write],
            [],
        )
    }

    fn invoke<'a>(
        self,
        _executor: cloud_terrastodon_execution::CloudTerrastodonExecutor,
    ) -> cloud_terrastodon_execution::ExecutionFuture<'a, Self::Output>
    where
        Self: 'a,
    {
        Box::pin(async { Err(eyre::eyre!("void shape probe must never execute")) })
    }
}

cloud_terrastodon_registry::register_thing!(ShapeProbeReportArgs);
cloud_terrastodon_registry::register_operation!(ShapeProbeReportArgs, internal);
cloud_terrastodon_registry::register_thing!(ShapeProbeVoidArgs);
cloud_terrastodon_registry::register_operation!(ShapeProbeVoidArgs, internal);

#[test]
fn registered_operation_shape_flag_and_depth_bypass_required_args() {
    let default_depth = app()
        .parse_from::<ShapeProbeCli>(["report", "--shape"])
        .unwrap_err();
    assert_eq!(default_depth.exit_code(), 0);
    let plain = strip_ansi_escapes::strip_str(default_depth.shape_text().unwrap());
    assert!(plain.contains("Vec<AppShapeTestReport> (list)"), "{plain}");
    assert!(plain.contains("AppShapeTestReport (struct)"), "{plain}");
    assert!(plain.contains("detail: AppShapeTestDetail"), "{plain}");
    assert!(!plain.contains("code: u32"), "{plain}");

    let deeper = app()
        .parse_from::<ShapeProbeCli>(["report", "--shape=3"])
        .unwrap_err();
    assert_eq!(deeper.exit_code(), 0);
    let deeper_plain = strip_ansi_escapes::strip_str(deeper.shape_text().unwrap());
    assert!(
        deeper_plain.contains("AppShapeTestDetail (struct)"),
        "{deeper_plain}"
    );
    assert!(deeper_plain.contains("code: u32"), "{deeper_plain}");

    let unit_output = app()
        .parse_from::<ShapeProbeCli>(["void-op", "--shape"])
        .unwrap_err();
    assert_eq!(unit_output.exit_code(), 0);
    let unit_plain = strip_ansi_escapes::strip_str(unit_output.shape_text().unwrap());
    assert!(
        unit_plain.contains("does not declare an output shape"),
        "{unit_plain}"
    );

    let root_group = app().parse_from::<ShapeProbeCli>(["--shape"]).unwrap_err();
    assert_eq!(root_group.exit_code(), 0);
    let root_plain = strip_ansi_escapes::strip_str(root_group.shape_text().unwrap());
    assert!(root_plain.contains("is a command group"), "{root_plain}");
    assert!(root_plain.contains("report"), "{root_plain}");
}

#[test]
fn shape_command_lists_filters_and_shows_registered_domain_shapes() {
    let list = app()
        .parse_from::<ShapeProbeCli>(["shape", "list"])
        .unwrap_err();
    assert_eq!(list.exit_code(), 0);
    let list_plain = strip_ansi_escapes::strip_str(list.shape_text().unwrap());
    assert!(list_plain.contains("AppShapeTestReport"), "{list_plain}");
    assert!(list_plain.contains("AppShapeTestDetail"), "{list_plain}");
    assert!(!list_plain.contains("() (tuple)"), "{list_plain}");
    assert!(
        !list_plain.contains("Vec<AppShapeTestReport>"),
        "wrapper container shapes should not clutter shape list:\n{list_plain}"
    );

    let filtered = app()
        .parse_from::<ShapeProbeCli>(["shape", "list", "AppShapeTestDetail"])
        .unwrap_err();
    assert_eq!(filtered.exit_code(), 0);
    let filtered_plain = strip_ansi_escapes::strip_str(filtered.shape_text().unwrap());
    assert!(
        filtered_plain.contains("AppShapeTestDetail"),
        "{filtered_plain}"
    );
    assert!(
        !filtered_plain.contains("AppShapeTestReport"),
        "{filtered_plain}"
    );

    let shown = app()
        .parse_from::<ShapeProbeCli>(["shape", "show", "AppShapeTestReport", "--depth", "3"])
        .unwrap_err();
    assert_eq!(shown.exit_code(), 0);
    let shown_plain = strip_ansi_escapes::strip_str(shown.shape_text().unwrap());
    assert!(
        shown_plain.contains("AppShapeTestReport (struct)"),
        "{shown_plain}"
    );
    assert!(
        shown_plain.contains("AppShapeTestDetail (struct)"),
        "{shown_plain}"
    );
    assert!(shown_plain.contains("code: u32"), "{shown_plain}");
}
