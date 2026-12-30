use crate::BuildTimestamp;
use crate::Version;
use crate::build_timestamp::set_build_timestamp;
use crate::cli::Cli;
use crate::cli::CloudTerrastodonCommand;
use crate::git_revision::GitRevision;
use crate::git_revision::set_git_revision;
use crate::version::full_version;
use crate::version::set_version;
#[cfg(windows)]
use crate::windows_shell_launch::launched_from_explorer;
use cloud_terrastodon_app::App;
use cloud_terrastodon_app::CliOutput;
use cloud_terrastodon_app::ParsedCli;
use cloud_terrastodon_auth::CredentialAuthenticationProvider;
use cloud_terrastodon_cache::WorkCacheActivity;
use eyre::Result;
#[cfg(windows)]
use std::ffi::OsString;
use std::process::ExitCode;
use std::process::Termination;
use std::sync::Arc;

pub fn entrypoint(
    version: Version,
    git_rev: GitRevision,
    build_timestamp: BuildTimestamp,
) -> Result<()> {
    cloud_terrastodon_app::prepare_process()?;
    cloud_terrastodon_shell::use_host_catalogue();

    let implementation_revision = git_rev.to_string();
    set_git_revision(git_rev)?;
    set_build_timestamp(build_timestamp)?;
    set_version(version)?;

    let mut args = std::env::args_os();
    let executable_name = args
        .next()
        .and_then(|path| {
            std::path::Path::new(&path)
                .file_name()
                .map(|name| name.to_string_lossy().into_owned())
        })
        .unwrap_or_else(|| "cloud_terrastodon".into());
    #[cfg(windows)]
    let args = (args.len() == 0 && launched_from_explorer())
        .then(|| OsString::from("egui"))
        .into_iter()
        .chain(args);
    // Interactive commands await terminal restoration and background-job shutdown.
    // Keep this owner cooperative; requests and scoped jobs cancel independently.
    let app = App::new(executable_name, full_version()?.to_string())
        .authentication_provider(Arc::new(CredentialAuthenticationProvider::configured()))
        .automatic_cancellation(false)
        .implementation_github("AAFC-Cloud/Cloud-Terrastodon", implementation_revision);
    let ParsedCli { host: cli, family } =
        match app.parse_registered_from::<Cli>(args)?.into_result() {
            Ok(output) => output.get(),
            Err(outcome) => {
                let status = outcome.report();
                std::process::exit(if status == ExitCode::SUCCESS { 0 } else { 1 });
            }
        };
    let enable_egui = matches!(
        cli.command.as_ref(),
        Some(CloudTerrastodonCommand::Egui(args)) if args.launches_window()
    );
    let capture_canvas_logs = matches!(
        cli.command.as_ref(),
        Some(CloudTerrastodonCommand::Excalidraw(_))
    );
    app.log_capture(enable_egui || capture_canvas_logs)
        .run_parsed(cli, move |cli, context| async move {
            let executor = context.executor();
            let log_capture = context.log_capture();
            if let Some(family) = family {
                return family.invoke(&executor).await;
            }
            match cli {
                Cli {
                    command: Some(CloudTerrastodonCommand::Shell(args)),
                    global_args,
                } => {
                    Box::pin(crate::terminal_stream::invoke(
                        args.invoke(&executor),
                        global_args.output_format,
                        &context.cancellation,
                    ))
                    .await
                }
                Cli {
                    command: Some(CloudTerrastodonCommand::Egui(args)),
                    ..
                } if args.launches_window() => {
                    // The standalone invocation's cache is still unacquired.
                    // Cache-backed GUI jobs own their own shared activity here.
                    let activity = WorkCacheActivity::new(executor.cache()?.root())?;
                    let log_capture = log_capture.ok_or_else(|| {
                        eyre::eyre!("egui requires application-owned log capture")
                    })?;
                    Box::pin(args.invoke_with_cache_activity(
                        &executor,
                        log_capture,
                        Some(activity),
                    ))
                    .await?;
                    Ok(CliOutput::none())
                }
                cli => Box::pin(cli.invoke(&context.cancellation, &executor, log_capture)).await,
            }
        })
}

#[cfg(test)]
mod tests {
    use super::*;
    use cloud_terrastodon_azure::CostManagementQueryResult;
    use cloud_terrastodon_azure::EntraUser;
    use cloud_terrastodon_azure::EntraUserPickRequest;
    use cloud_terrastodon_azure::UnifiedRoleDefinitionsAndAssignments;
    use cloud_terrastodon_registry::ArbitraryBytes;
    use cloud_terrastodon_registry::CONTRACT_REGISTRATION_POINTS;
    use cloud_terrastodon_registry::DiscoveryPlan;
    use cloud_terrastodon_registry::FunctionKind;
    use cloud_terrastodon_registry::THING_REGISTRATION_POINTS;
    use cloud_terrastodon_registry::Thing;
    use cloud_terrastodon_registry::describe_shape;
    use cloud_terrastodon_registry::explicit_arbitrary_registrations;
    use cloud_terrastodon_registry::known_arbitrary_values;
    use cloud_terrastodon_registry::known_things;
    use cloud_terrastodon_registry_execution::Function;
    use cloud_terrastodon_registry_execution::known_functions;
    use facet::Facet;
    use std::collections::BTreeMap;
    use std::sync::Arc;

    #[test]
    fn cli_schema_builds() {
        let _ = figue::builder::<Cli>()
            .expect("CLI schema should be valid")
            .help(|help| {
                help.version(full_version().unwrap().to_string())
                    .include_implementation_source_file(true)
                    .include_implementation_github_url("AAFC-Cloud/Cloud-Terrastodon", "unknown")
            })
            .build();
    }

    fn rendered_cli_help(arguments: &[&str]) -> String {
        let app = App::new("cloud_terrastodon", "test")
            .implementation_github("AAFC-Cloud/Cloud-Terrastodon", "test");
        match app
            .parse_registered_from::<Cli>(arguments.iter().copied())
            .expect("expected a valid mounted CLI schema")
            .into_result()
        {
            Err(figue::DriverError::Help { text, .. }) => text,
            other => panic!("expected parse-only help, got {other:?}"),
        }
    }

    #[test]
    fn egui_demo_mode_configuration_dispatches_without_window_launch() -> Result<()> {
        let app = App::new("cloud_terrastodon", "test");
        for (arguments, launch) in [
            (vec!["egui"], true),
            (vec!["egui", "demo-mode", "set", "demo-account"], false),
            (vec!["egui", "demo-mode", "clear"], false),
        ] {
            let cli = app
                .parse_registered_from::<Cli>(arguments)?
                .into_result()?
                .get();
            let Some(CloudTerrastodonCommand::Egui(args)) = cli.host.command else {
                eyre::bail!("expected an egui command");
            };
            assert_eq!(args.launches_window(), launch);
        }
        let help = rendered_cli_help(&["egui", "demo-mode", "--help"]);
        assert!(help.contains("set"));
        assert!(help.contains("clear"));
        Ok(())
    }

    #[tokio::test]
    async fn native_shell_help_uses_mounted_figue_docs() -> Result<()> {
        cloud_terrastodon_command::CancellationToken::new()
            .with_async_scope(async |scope| {
                let help = cloud_terrastodon_shell::HelpCommand {
                    command: vec!["azure".into(), "dev-ops".into(), "rest".into()],
                    text: false,
                    short: false,
                }
                .text(&scope)?;
                for marker in [
                    "USAGE:",
                    "--output-format",
                    "--auth-source",
                    "Implementation:",
                    "azure_devops_rest_command_cli.rs",
                ] {
                    assert!(help.contains(marker), "Missing {marker} in {help}");
                }
                eyre::Ok(())
            })
            .await
    }

    #[test]
    fn azure_devops_help_uses_organization_as_canonical_flag() {
        for arguments in [
            vec!["az", "devops", "project", "list", "--help"],
            vec!["az", "devops", "rest", "--help"],
        ] {
            let help = rendered_cli_help(&arguments);
            assert!(
                help.contains("--organization"),
                "expected canonical --organization in help for {arguments:?}:\n{help}"
            );
        }
    }

    #[test]
    fn root_and_tenant_leaf_help_include_all_globals_and_complete_docs() {
        for arguments in [vec!["--help"], vec!["az", "tenant", "default", "--help"]] {
            let help = rendered_cli_help(&arguments);
            for spelling in [
                "--[no-]debug",
                "--log-filter <DIRECTIVE>",
                "--log-file-filter <DIRECTIVE>",
                "--log-file <FILE|DIR>",
                "--output-format <FORMAT>",
                "--[no-]help",
                "--[no-]html-help",
                "--[no-]version",
                "--completions",
                "--export-jsonschemas",
            ] {
                assert_eq!(
                    help.matches(spelling).count(),
                    1,
                    "{arguments:?}: {spelling}\n{help}"
                );
            }
            let prose = help.split_whitespace().collect::<Vec<_>>().join(" ");
            assert!(!prose.contains("--auth-source"), "{help}");
            assert!(
                help.contains("AAFC-Cloud/Cloud-Terrastodon/blob/test/"),
                "{help}"
            );
        }
    }

    #[test]
    fn tenant_leaf_parses_all_global_arguments_without_invocation() {
        let cli = App::new("ct", "test")
            .parse_registered_from::<Cli>([
                "az",
                "tenant",
                "default",
                "example-tenant",
                "--debug",
                "--log-level",
                "trace",
                "--log-file-filter",
                "debug",
                "--log-file",
                "logs.ndjson",
            ])
            .expect("expected a valid mounted CLI schema")
            .into_result()
            .expect("synthetic CLI arguments should parse")
            .get();
        assert!(cli.host.global_args.debug);
        assert_eq!(cli.host.global_args.log_filter, "trace");
        assert_eq!(
            cli.host.global_args.log_file_filter.as_deref(),
            Some("debug")
        );
        assert_eq!(
            cli.host.global_args.log_file.as_deref(),
            Some(std::path::Path::new("logs.ndjson"))
        );
    }

    #[test]
    fn registry_things_have_unique_shapes() {
        let mut by_shape = BTreeMap::<String, Vec<String>>::new();

        for thing in known_things() {
            by_shape
                .entry(describe_shape(thing.shape))
                .or_default()
                .push(format_thing_registration(thing));
        }

        let duplicates = collect_duplicates(by_shape);
        assert!(
            duplicates.is_empty(),
            "duplicate thing registrations found:\n{}",
            duplicates.join("\n")
        );
    }

    #[test]
    fn registry_functions_have_unique_signatures() {
        let mut by_signature = BTreeMap::<String, Vec<String>>::new();

        for function in known_functions() {
            by_signature
                .entry(function_signature(function))
                .or_default()
                .push(format_function_registration(function));
        }

        let duplicates = collect_duplicates(by_signature);
        assert!(
            duplicates.is_empty(),
            "duplicate function registrations found:\n{}",
            duplicates.join("\n")
        );
    }

    #[test]
    fn entra_user_pick_request_is_registered_with_typed_many_output() {
        let registrations = known_functions()
            .iter()
            .filter(|function| {
                function.input_shape.is_shape(EntraUserPickRequest::SHAPE)
                    && function.output_shape.is_shape(Vec::<Arc<EntraUser>>::SHAPE)
                    && function.is_async()
            })
            .collect::<Vec<_>>();

        assert_eq!(
            registrations.len(),
            1,
            "expected one Entra user picker registration"
        );
        assert_eq!(registrations[0].label, "execute");
    }

    #[test]
    fn async_requests_declare_effects() {
        let mut missing = known_functions()
            .iter()
            .filter(|function| function.kind == FunctionKind::AsyncInvoke)
            .filter(|function| function.effects().is_empty())
            .map(|function| {
                format!(
                    "{} at {}",
                    function_signature(function),
                    function.registration_site,
                )
            })
            .collect::<Vec<_>>();
        missing.sort();
        assert!(
            missing.is_empty(),
            "async requests must explicitly declare at least one effect:\n{}",
            missing.join("\n"),
        );
    }

    #[test]
    fn async_request_outputs_have_fake_response_generators() {
        // These semantic results are deliberately outside response simulation.
        // A derived generator would fabricate invalid relationships. Keep this
        // list typed and narrow so new service outputs still require review.
        let unsupported = [
            (
                DiscoveryPlan::SHAPE,
                "a discovery graph must reference the supplied linked catalog",
            ),
            (
                CostManagementQueryResult::SHAPE,
                "cost rows must conform to their corresponding column schema",
            ),
            (
                UnifiedRoleDefinitionsAndAssignments::SHAPE,
                "role assignments must reference the included role definitions",
            ),
        ];
        for (shape, reason) in unsupported {
            assert!(
                !known_arbitrary_values()
                    .iter()
                    .any(|generator| generator.output_shape.is_shape(shape)),
                "{} now has a generator; review its invariant and remove the exception: {reason}",
                describe_shape(shape),
            );
        }
        let mut missing = known_functions()
            .iter()
            .filter(|function| function.kind == FunctionKind::AsyncInvoke)
            .filter(|function| {
                !unsupported
                    .iter()
                    .any(|(shape, _)| function.output_shape.is_shape(shape))
            })
            .filter(|function| {
                !known_arbitrary_values()
                    .iter()
                    .any(|candidate| candidate.output_shape.is_shape(function.output_shape))
            })
            .map(|function| {
                let output_shape = describe_shape(function.output_shape);
                (
                    output_shape.clone(),
                    format!(
                        "{}\n  missing fake response generator for async output {}\n  async request: {} at {}",
                        output_shape,
                        output_shape,
                        function_signature(function),
                        function.registration_site,
                    ),
                )
            })
            .collect::<Vec<_>>();
        missing.sort_by(|left, right| left.0.cmp(&right.0));
        let missing = missing
            .into_iter()
            .map(|(_, message)| message)
            .collect::<Vec<_>>();

        assert!(
            missing.is_empty(),
            "missing fake response generators for async request outputs:\n{}",
            missing.join("\n")
        );
    }
    #[test]
    fn all_contract_registrations_resolve_a_registered_thing() {
        let missing = CONTRACT_REGISTRATION_POINTS
            .iter()
            .filter_map(|entry| entry.thing().err().map(|error| format!("{error:#}")))
            .collect::<Vec<_>>();
        assert!(
            missing.is_empty(),
            "contract registrations missing a linked Thing:\n{}",
            missing.join("\n")
        );
    }

    #[test]
    fn arbitrary_value_registrations_include_all_automatic_collection_forms() {
        // Registering metadata or an editable value does not promise that it
        // can be fabricated. In particular, plans and registered handles depend
        // on the linked catalog. Once both a value and its arbitrary constructor
        // are explicitly registered, all supplied companions must be usable.
        let explicit_arbitrary = explicit_arbitrary_registrations();
        let mut missing = THING_REGISTRATION_POINTS
            .iter()
            .filter(|thing| {
                explicit_arbitrary
                    .iter()
                    .any(|generator| generator.output_shape.is_shape(thing.shape))
            })
            .flat_map(|thing| thing.collection_forms())
            .filter(|thing| {
                !known_arbitrary_values()
                    .iter()
                    .any(|generator| generator.output_shape.is_shape(thing.shape))
            })
            .map(|thing| {
                let shape_name = describe_shape(thing.shape);
                (
                    shape_name.clone(),
                    format!(
                        "{}\n  missing: arbitrary {} -> {}\n  registered: {}",
                        shape_name,
                        describe_shape(ArbitraryBytes::SHAPE),
                        describe_shape(thing.shape),
                        format_thing_registration(thing),
                    ),
                )
            })
            .collect::<Vec<_>>();
        missing.sort_by(|left, right| left.0.cmp(&right.0));
        let missing = missing
            .into_iter()
            .map(|(_, message)| message)
            .collect::<Vec<_>>();

        assert!(
            missing.is_empty(),
            "missing arbitrary companion registrations:\n{}",
            missing.join("\n")
        );
    }

    #[test]
    fn all_registered_operations_expand_valid_acyclic_action_spaces() -> Result<()> {
        use cloud_terrastodon_registry::Effect;
        use cloud_terrastodon_registry::RegisteredOperation;

        let operations = RegisteredOperation::catalogue()?;
        assert!(
            operations.len() >= 430,
            "expected full migrated SDK and CLI operations in RegisteredOperation::catalogue(), found {}",
            operations.len()
        );

        for (thing, operation) in operations {
            let space = operation.action_space()?;
            assert!(
                !space.subspaces.is_empty(),
                "operation {} must declare at least one action subspace",
                describe_shape(thing.shape)
            );
            let mut union_effects: Vec<Effect> = Vec::new();
            for entry in &space.subspaces {
                let snapshot = operation.expand_snapshot(entry.index)?;
                assert_eq!(snapshot.subspace, entry.name);
                for effect in snapshot.transitive_effects() {
                    if !union_effects.contains(&effect) {
                        union_effects.push(effect);
                    }
                }
            }
            assert_eq!(
                operation.possible_effects()?,
                union_effects,
                "possible_effects mismatch on {}",
                describe_shape(thing.shape)
            );
        }
        Ok(())
    }

    #[test]
    fn agent_chat_catalogue_exposes_full_non_interactive_cli_surface_and_hides_interactive_commands()
    -> Result<()> {
        use cloud_terrastodon_azure_devops_cli::azure_devops_rest_command_cli::AzureDevOpsRestArgs;
        use cloud_terrastodon_azure_devops_cli::work_item::copy::AzureDevOpsWorkItemCopyArgs;
        use cloud_terrastodon_ollama_cli::OllamaApprovalsSettingsArgs;
        use cloud_terrastodon_registry::RegisteredOperation;
        use cloud_terrastodon_shell::AgentShellCommand;
        use cloud_terrastodon_shell::CloudTerrastodonShellContext;
        use std::collections::BTreeSet;

        let visible = AgentShellCommand::catalogue_for_context(
            &CloudTerrastodonShellContext::agent_chat(true, false),
        )?;
        let names = visible
            .iter()
            .map(|command| command.name.as_str())
            .collect::<BTreeSet<_>>();
        assert!(
            names.len() >= 250,
            "expected the full non-interactive CT CLI surface in Agent Chat, found {}",
            names.len()
        );

        for expected in [
            "account list",
            "account login azure",
            "account show",
            "azure dev-ops build definition folder prune",
            "azure dev-ops build list",
            "azure dev-ops project list",
            "azure dev-ops rest",
            "azure dev-ops work-item copy",
            "azure dev-ops work-item show",
            "azure entra user show",
            "azure pim setup",
            "azure resource-group list",
            "azure storage account list",
            "azure subscription list",
            "azure tenant list",
            "azure tenant show-default",
            "azure vm publisher list",
            "cache list",
            "clean",
            "dump plan",
            "dump-azure-dev-ops",
            "extract-uuid",
            "get-path",
            "helix server list",
            "helix ticket list",
            "helix work-order list",
            "jwt decode",
            "nslookup",
            "ollama approvals settings",
            "ollama model list",
            "ollama run",
            "outage investigate",
            "registry entry list",
            "rest",
            "source hunt",
            "tea tenant list",
            "terraform audit",
            "test list",
        ] {
            assert!(
                names.contains(expected),
                "expected {expected:?} in Agent Chat catalogue"
            );
        }

        for interactive in [
            "account login azure-devops",
            "account login helix",
            "account logout all",
            "azure dev-ops build definition tui",
            "azure dev-ops work-item browse",
            "azure pim activate",
            "azure resource-group browse",
            "azure role assignment create",
            "azure tag for-cleanup",
            "azure vm browse",
            "cache clean-tui",
            "dump-everything",
            "egui",
            "excalidraw interactive",
            "ollama shell",
            "pick",
            "ratatui",
            "shell",
            "tea issue browse",
            "terraform apply",
            "terraform source generate",
        ] {
            assert!(
                !names.contains(interactive),
                "interactive command {interactive:?} must remain excluded from Agent Chat"
            );
        }

        // Verify alias resolution across host and mounted families.
        assert_eq!(
            AgentShellCommand::resolve("tf audit")?.name,
            "terraform audit"
        );
        assert_eq!(
            AgentShellCommand::resolve("gitea tenant list")?.name,
            "tea tenant list"
        );
        assert_eq!(
            AgentShellCommand::resolve("az sub list")?.name,
            "azure subscription list"
        );
        assert_eq!(
            AgentShellCommand::resolve("azdo rest")?.name,
            "azure dev-ops rest"
        );

        // Verify multi-mode commands distinguish read-only vs mutating subspaces.
        for shape in [
            crate::cli::rest::RestArgs::SHAPE,
            crate::cli::outage::OutageInvestigateArgs::SHAPE,
            AzureDevOpsRestArgs::SHAPE,
            AzureDevOpsWorkItemCopyArgs::SHAPE,
            OllamaApprovalsSettingsArgs::SHAPE,
        ] {
            let operation = RegisteredOperation::for_shape(shape)?
                .expect("multi-mode operation must be registered");
            assert!(
                operation.has_read_only_subspace()?,
                "{} should declare a read-only subspace",
                describe_shape(shape)
            );
            assert!(
                operation.action_space()?.subspaces.len() >= 2,
                "{} should declare both read-only and mutating subspaces",
                describe_shape(shape)
            );
        }

        Ok(())
    }

    #[tokio::test]
    async fn migrated_cli_operation_enforces_read_only_policy_across_child_operations() -> Result<()>
    {
        use cloud_terrastodon_cache::WorkCache;
        use cloud_terrastodon_command::CancellationToken;
        use cloud_terrastodon_execution::AnonymousAuthenticationProvider;
        use cloud_terrastodon_execution::CloudTerrastodonExecutor;
        use cloud_terrastodon_execution::ReadOnlyAuthorizationPolicy;
        use cloud_terrastodon_shell::CloudTerrastodonShellExpression;

        CancellationToken::new()
            .with_async_scope(async |scope| {
                let executor = CloudTerrastodonExecutor::new(
                    WorkCache::temporary()?,
                    Arc::new(AnonymousAuthenticationProvider),
                    scope,
                )
                .with_authorization_policy(Arc::new(ReadOnlyAuthorizationPolicy));

                // Read-only REST call passes read-only policy; mutating REST call is blocked.
                let read_rest: CloudTerrastodonShellExpression =
                    "rest --method GET --url https://management.azure.com/subscriptions --auth-source none"
                        .parse()?;
                assert!(read_rest.review_read_only()?[0].subspace_snapshot().is_read_only());

                let write_rest: CloudTerrastodonShellExpression =
                    "rest --method POST --url https://management.azure.com/subscriptions --auth-source none"
                        .parse()?;
                assert!(
                    write_rest.prepare_read_only(&executor, None).await.is_err(),
                    "mutating REST POST must be rejected in read-only mode"
                );

                // A migrated CLI operation backed by a migrated SDK Operation
                // exposes a full read-only snapshot and passes read-only policy inspection
                // up to the offline authentication boundary.
                let sub_list_review: CloudTerrastodonShellExpression =
                    "az sub list --auth-source none".parse()?;
                let stage = &sub_list_review.review_read_only()?[0];
                let snapshot = stage.subspace_snapshot();
                assert!(snapshot.is_read_only());
                assert!(
                    !snapshot.children.is_empty(),
                    "az sub list should expose its transitive child operations"
                );
                let sub_list: CloudTerrastodonShellExpression =
                    "az sub list --auth-source none".parse()?;
                let error = match sub_list.prepare_read_only(&executor, None).await {
                    Ok(prepared) => prepared
                        .invoke(&executor)
                        .await
                        .expect_err("auth-source none should fail offline"),
                    Err(error) => error,
                };
                assert!(
                    format!("{error:#}").contains("authentication is disabled"),
                    "unexpected error (expected offline auth failure after read-only admission): {error:#}"
                );
                Ok(())
            })
            .await
    }

    #[tokio::test]
    async fn manual_notebook_runs_admit_write_commands_while_auto_eval_stays_read_only()
    -> Result<()> {
        use cloud_terrastodon_cache::WorkCache;
        use cloud_terrastodon_command::CancellationToken;
        use cloud_terrastodon_execution::AnonymousAuthenticationProvider;
        use cloud_terrastodon_execution::CloudTerrastodonExecutor;
        use cloud_terrastodon_shell::CloudTerrastodonShellExpression;

        CancellationToken::new()
            .with_async_scope(async |scope| {
                let executor = CloudTerrastodonExecutor::new(
                    WorkCache::temporary()?,
                    Arc::new(AnonymousAuthenticationProvider),
                    scope,
                );
                let command =
                    "az devops org add synthetic-org --tenant 00000000-0000-4000-8000-000000000001";

                let reviewed = command
                    .parse::<CloudTerrastodonShellExpression>()?
                    .review_notebook()?;
                assert_eq!(reviewed.len(), 1);
                assert_eq!(reviewed[0].command, "azure dev-ops organization add");

                let prepared = command
                    .parse::<CloudTerrastodonShellExpression>()?
                    .prepare_notebook(&executor)
                    .await?;
                assert_eq!(prepared.stages().len(), 1);
                assert_eq!(
                    prepared.stages()[0].command,
                    "azure dev-ops organization add"
                );

                let auto_err = command
                    .parse::<CloudTerrastodonShellExpression>()?
                    .prepare_notebook_with_variables(&executor, None, true)
                    .await
                    .err()
                    .expect("automatic read-only notebook evaluation must reject write commands");
                assert!(
                    format!("{auto_err:#}").contains("unavailable in read-only mode"),
                    "{auto_err:#}"
                );
                Ok(())
            })
            .await
    }

    #[test]
    fn build_folder_prune_action_space_distinguishes_dry_run_and_prune_subspaces() -> Result<()> {
        use cloud_terrastodon_azure_devops_cli::build::definition::folder::prune::AzureDevOpsBuildDefinitionFolderPruneArgs;
        use cloud_terrastodon_registry::Effect;
        use cloud_terrastodon_registry::RegisteredOperation;

        let operation =
            RegisteredOperation::for_shape(AzureDevOpsBuildDefinitionFolderPruneArgs::SHAPE)?
                .expect("build folder prune CLI should be a RegisteredOperation");
        let space = operation.action_space()?;
        assert_eq!(space.subspaces.len(), 2);

        let dry_run_entry = space
            .subspace("dry-run")
            .expect("prune should declare dry-run subspace");
        let prune_entry = space
            .subspace("prune")
            .expect("prune should declare prune subspace");

        assert!(operation.has_read_only_subspace()?);
        let docs = operation.read_only_subspace_docs()?;
        assert!(
            docs.iter().any(|line| line.contains("--dry-run")),
            "expected dry-run subspace doc comments to document --dry-run, got {docs:?}"
        );

        let dry_run = operation.expand_snapshot(dry_run_entry.index)?;
        assert!(dry_run.is_read_only());
        assert_eq!(dry_run.transitive_effects(), vec![Effect::Read]);

        let prune = operation.expand_snapshot(prune_entry.index)?;
        assert!(!prune.is_read_only());
        assert_eq!(
            prune.transitive_effects(),
            vec![Effect::Read, Effect::Write]
        );
        assert!(dry_run.covers(&prune).is_err());
        Ok(())
    }

    #[test]
    fn arbitrary_operation_instances_always_select_declared_subspaces() -> Result<()> {
        use arbitrary::Arbitrary;
        use arbitrary::Unstructured;
        use cloud_terrastodon_azure::AzureResourceGroupListRequest;
        use cloud_terrastodon_azure_cli::resource_group::AzureResourceGroupListArgs;
        use cloud_terrastodon_azure_devops::AzureDevOpsBuildDefinitionListRequest;
        use cloud_terrastodon_azure_devops::AzureDevOpsBuildFolderDeleteRequest;
        use cloud_terrastodon_azure_devops::AzureDevOpsBuildFolderListRequest;
        use cloud_terrastodon_azure_devops::AzureDevOpsBuildFolderPruneRequest;
        use cloud_terrastodon_azure_devops::AzureDevOpsGroupsListRequest;
        use cloud_terrastodon_azure_devops::AzureDevOpsProjectsListRequest;
        use cloud_terrastodon_execution::Operation;
        use cloud_terrastodon_execution::operation_snapshot;
        use cloud_terrastodon_registry::RegisteredOperation;

        fn fuzz_operation<T>() -> Result<()>
        where
            T: Operation + Facet<'static> + for<'a> Arbitrary<'a>,
        {
            let operation = RegisteredOperation::for_shape(T::SHAPE)?
                .expect("fuzzed operation must be registered");
            let space = operation.action_space()?;
            for seed in 0u8..32 {
                let bytes: Vec<u8> = (0u16..512)
                    .map(|index| seed.wrapping_mul(31).wrapping_add((index & 0xff) as u8))
                    .collect();
                let mut unstructured = Unstructured::new(&bytes);
                let Ok(instance) = T::arbitrary(&mut unstructured) else {
                    continue;
                };
                let snapshot = operation_snapshot(&instance)?;
                let entry = space.subspace(&snapshot.subspace).unwrap_or_else(|| {
                    panic!(
                        "instance of {} selected undeclared subspace {:?}",
                        describe_shape(T::SHAPE),
                        snapshot.subspace
                    )
                });
                assert_eq!(snapshot, operation.expand_snapshot(entry.index)?);
            }
            Ok(())
        }

        fuzz_operation::<AzureResourceGroupListRequest>()?;
        fuzz_operation::<AzureResourceGroupListArgs>()?;
        fuzz_operation::<AzureDevOpsProjectsListRequest<'static>>()?;
        fuzz_operation::<AzureDevOpsGroupsListRequest<'static>>()?;
        fuzz_operation::<AzureDevOpsBuildFolderListRequest<'static>>()?;
        fuzz_operation::<AzureDevOpsBuildDefinitionListRequest<'static>>()?;
        fuzz_operation::<AzureDevOpsBuildFolderDeleteRequest<'static>>()?;
        fuzz_operation::<AzureDevOpsBuildFolderPruneRequest<'static>>()?;
        Ok(())
    }

    #[test]
    fn cli_shape_flag_resolves_host_and_mounted_operations_without_auth_or_required_args()
    -> Result<()> {
        let app = App::new("cloud_terrastodon", "test");
        let parse_shape = |args: &[&str]| -> Result<String> {
            let err = app
                .parse_registered_from::<Cli>(args.iter().copied())?
                .unwrap_err();
            assert_eq!(
                err.exit_code(),
                0,
                "expected exit code 0 for {args:?}, got {err}"
            );
            let text = err
                .shape_text()
                .unwrap_or_else(|| panic!("expected DriverError::Shape for {args:?}, got {err:?}"));
            Ok(strip_ansi(text))
        };

        // Host subcommand RegisteredOperation: default depth and deeper depth.
        let ollama_depth_2 = parse_shape(&["ollama", "model", "list", "--shape"])?;
        assert!(
            ollama_depth_2.contains("Vec<OllamaModel> (list)"),
            "{ollama_depth_2}"
        );
        assert!(
            ollama_depth_2.contains("OllamaModel (struct)"),
            "{ollama_depth_2}"
        );
        assert!(
            ollama_depth_2.contains("details: Option<OllamaModelDetails>"),
            "{ollama_depth_2}"
        );
        assert!(
            !ollama_depth_2.contains("OllamaModelDetails (struct)"),
            "{ollama_depth_2}"
        );

        let ollama_depth_3 = parse_shape(&["ollama", "model", "list", "--shape=3"])?;
        assert!(
            ollama_depth_3.contains("OllamaModelDetails (struct)"),
            "{ollama_depth_3}"
        );

        // Mounted RegisteredCliFamily operation (`az sub list`).
        let sub_list = parse_shape(&["az", "sub", "list", "--shape"])?;
        assert!(
            sub_list.contains("SubscriptionListOutput (transparent -> Vec<TenantSubscriptions>)"),
            "{sub_list}"
        );
        assert!(
            sub_list.contains("TenantSubscriptions (struct)"),
            "{sub_list}"
        );

        // Mounted RegisteredCliFamily operation with required positional & named flags
        // (`az devops work-item show`) succeeds without passing those arguments or auth.
        let work_item = parse_shape(&["az", "devops", "work-item", "show", "--shape"])?;
        assert!(
            work_item.contains("WorkItem") || work_item.contains("AzureDevOpsWorkItem"),
            "{work_item}"
        );

        // Unit-output RegisteredOperation reports no declared output shape.
        let clean_shape = parse_shape(&["clean", "--shape"])?;
        assert!(
            clean_shape.contains("does not declare an output shape"),
            "{clean_shape}"
        );

        // Mounted command group lists subcommands cleanly.
        let azure_group = parse_shape(&["az", "--shape"])?;
        assert!(azure_group.contains("is a command group"), "{azure_group}");
        assert!(azure_group.contains("subscription"), "{azure_group}");
        Ok(())
    }

    #[test]
    fn cli_shape_command_lists_filters_and_shows_registered_domain_shapes() -> Result<()> {
        let app = App::new("cloud_terrastodon", "test");
        let parse_shape = |args: &[&str]| -> Result<String> {
            let err = app
                .parse_registered_from::<Cli>(args.iter().copied())?
                .unwrap_err();
            assert_eq!(err.exit_code(), 0, "{args:?}: {err}");
            let text = err
                .shape_text()
                .unwrap_or_else(|| panic!("expected DriverError::Shape for {args:?}, got {err:?}"));
            Ok(strip_ansi(text))
        };

        let list = parse_shape(&["shape", "list"])?;
        let line_count = list.lines().count();
        assert!(
            line_count >= 200,
            "expected rich registered domain shape catalogue, found {line_count} entries"
        );
        for expected in ["OllamaModel", "Subscription", "EntraUser"] {
            assert!(
                list.contains(expected),
                "expected {expected} in `shape list`"
            );
        }
        assert!(
            !list.lines().any(|line| line.starts_with("() (tuple)")),
            "unit tuple must not appear in `shape list`"
        );
        assert!(
            !list.lines().any(|line| line.starts_with("Vec<")),
            "wrapper container shapes must not clutter `shape list`"
        );

        let filtered = parse_shape(&["shape", "list", "OllamaModel"])?;
        assert!(filtered.contains("OllamaModel"), "{filtered}");
        assert!(!filtered.contains("EntraUser"), "{filtered}");

        let shown = parse_shape(&["shape", "show", "OllamaModel", "--depth", "3"])?;
        assert!(shown.contains("OllamaModel (struct)"), "{shown}");
        assert!(shown.contains("OllamaModelDetails (struct)"), "{shown}");

        let shown_sub = parse_shape(&["shape", "show", "Subscription"])?;
        assert!(shown_sub.contains("Subscription (struct)"), "{shown_sub}");

        let shape_help = rendered_cli_help(&["shape", "--help"]);
        assert!(shape_help.contains("list"), "{shape_help}");
        assert!(shape_help.contains("show"), "{shape_help}");

        let root_help = rendered_cli_help(&["--help"]);
        assert!(root_help.contains("--shape"), "{root_help}");
        assert!(root_help.contains("shape"), "{root_help}");

        let Err(figue::DriverError::Completions { script }) = app
            .parse_registered_from::<Cli>(["--completions", "bash"])?
            .into_result()
        else {
            panic!("expected Bash completions");
        };
        assert!(
            script.contains("--shape") && script.contains("shape"),
            "{script}"
        );
        Ok(())
    }

    #[tokio::test]
    async fn shell_shape_flag_works_in_notebooks_for_host_and_mounted_commands() -> Result<()> {
        use cloud_terrastodon_cache::WorkCache;
        use cloud_terrastodon_command::CancellationToken;
        use cloud_terrastodon_execution::AnonymousAuthenticationProvider;
        use cloud_terrastodon_execution::CloudTerrastodonExecutor;
        use cloud_terrastodon_shell::CloudTerrastodonShellExpression;
        use cloud_terrastodon_shell::ShellShapeType;

        CancellationToken::new()
            .with_async_scope(async |scope| {
                let executor = CloudTerrastodonExecutor::new(
                    WorkCache::temporary()?,
                    Arc::new(AnonymousAuthenticationProvider),
                    scope,
                );
                for (source, expected_type) in [
                    ("ollama model list --shape", "OllamaModel"),
                    ("ollama model list --shape=3", "OllamaModelDetails"),
                    ("az sub list --shape", "SubscriptionListOutput"),
                    ("az devops work-item show --shape", "WorkItem"),
                ] {
                    let review = source
                        .parse::<CloudTerrastodonShellExpression>()?
                        .review_read_only()?;
                    assert_eq!(review.len(), 1, "{source}");
                    assert_eq!(review[0].command, "shape show", "{source}");
                    let expr: CloudTerrastodonShellExpression = source.parse()?;
                    let output = expr
                        .prepare_read_only(&executor, None)
                        .await?
                        .invoke(&executor)
                        .await?;
                    let types = output.peek_facet().unwrap().get::<Vec<ShellShapeType>>()?;
                    assert!(
                        types.iter().any(|ty| ty.type_name.contains(expected_type)),
                        "{source}: expected {expected_type} in {:?}",
                        types.iter().map(|ty| &ty.type_name).collect::<Vec<_>>()
                    );
                }
                eyre::Ok(())
            })
            .await
    }

    fn strip_ansi(input: &str) -> String {
        let mut out = String::with_capacity(input.len());
        let mut chars = input.chars();
        while let Some(ch) = chars.next() {
            if ch == '\x1b' && chars.as_str().starts_with('[') {
                let _ = chars.next();
                for seq in chars.by_ref() {
                    if ('@'..='~').contains(&seq) {
                        break;
                    }
                }
            } else {
                out.push(ch);
            }
        }
        out
    }

    fn collect_duplicates(by_key: BTreeMap<String, Vec<String>>) -> Vec<String> {
        by_key
            .into_iter()
            .filter_map(|(key, registrations)| {
                (registrations.len() > 1)
                    .then(|| format!("{key}\n  {}", registrations.join("\n  ")))
            })
            .collect()
    }

    fn function_signature(function: Function) -> String {
        format!(
            "{} {} -> {} ({:?} | {:?} | {})",
            function.label,
            describe_shape(function.input_shape),
            describe_shape(function.output_shape),
            function.receiver_mode,
            function.kind,
            function.trait_contract,
        )
    }

    fn format_function_registration(function: Function) -> String {
        format!(
            "effects: {} at {}",
            format_effects(function.effects()),
            function.registration_site,
        )
    }

    fn format_thing_registration(thing: &Thing) -> String {
        format!("at {}", thing.registration_site)
    }

    fn format_effects(effects: &[cloud_terrastodon_registry::Effect]) -> String {
        if effects.is_empty() {
            "[]".to_string()
        } else {
            format!("{:?}", effects)
        }
    }
}
