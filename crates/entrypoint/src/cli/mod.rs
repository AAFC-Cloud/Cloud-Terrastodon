use arbitrary::Arbitrary;
use facet::Facet;
pub mod command;
pub mod global_args;
pub mod output {
    pub use cloud_terrastodon_app::CliOutput;
    pub use cloud_terrastodon_app::CliOutputValue;
    pub use cloud_terrastodon_app::OutputFormat;
}

use crate::menu::menu_loop;
use cloud_terrastodon_app::CliOutput;
use cloud_terrastodon_command::CancellationScope;
use cloud_terrastodon_execution::CloudTerrastodonExecutor;
use cloud_terrastodon_shell::SHELL_CLI_SOURCES;
use cloud_terrastodon_shell::ShellCliSource;
pub use command::*;
pub use global_args::GlobalArgs;
use teamy_tracing::capture::LogBuffer;

/// Global arguments and commands defined by the Cloud Terrastodon host.
#[derive(Facet, Debug)]
#[facet(rename = "cloud_terrastodon")]
pub struct Cli {
    #[facet(flatten)]
    pub global_args: GlobalArgs,

    #[facet(figue::subcommand, default)]
    pub command: Option<CloudTerrastodonCommand>,
}

#[linkme::distributed_slice(SHELL_CLI_SOURCES)]
static APPLICATION_CLI: ShellCliSource = ShellCliSource::of::<Cli>().with_native_help(native_help);

fn native_help(path: &str) -> Option<String> {
    use std::collections::HashMap;
    use std::sync::LazyLock;
    use std::sync::Mutex;

    type NativeHelpCache = Mutex<HashMap<(String, String), Option<String>>>;

    static CACHE: LazyLock<NativeHelpCache> = LazyLock::new(Default::default);
    let version_key = format!(
        "{}|{}",
        crate::version::full_version()
            .map(|version| version.to_string())
            .unwrap_or_default(),
        crate::git_revision::git_revision()
            .map(|revision| revision.to_string())
            .unwrap_or_default(),
    );
    let cache_key = (path.to_owned(), version_key);
    if let Some(cached) = CACHE
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .get(&cache_key)
        .cloned()
    {
        return cached;
    }
    let rendered = match try_native_help(path) {
        Ok(help) => help,
        Err(error) => {
            tracing::warn!(%error, path, "Native help unavailable");
            None
        }
    };
    CACHE
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .insert(cache_key, rendered.clone());
    rendered
}

fn try_native_help(path: &str) -> eyre::Result<Option<String>> {
    let executable = std::env::current_exe()?;
    let app = cloud_terrastodon_app::App::new(
        executable
            .file_name()
            .ok_or_else(|| eyre::eyre!("Missing executable name"))?
            .to_string_lossy()
            .into_owned(),
        crate::version::full_version()?.to_string(),
    )
    .implementation_github(
        "AAFC-Cloud/Cloud-Terrastodon",
        crate::git_revision::git_revision()?.to_string(),
    );
    Ok(
        match app
            .parse_registered_from::<Cli>(path.split_whitespace().chain(["--help"]))?
            .into_result()
        {
            Err(figue::DriverError::Help { text, .. }) => Some(text),
            _ => None,
        },
    )
}

impl cloud_terrastodon_app::ApplicationCli for Cli {
    fn global_args(&self) -> &GlobalArgs {
        &self.global_args
    }

    fn decode_config_value(
        value: &figue::ConfigValue,
    ) -> Result<Self, figue::ConfigValueDeserializeError> {
        let figue::ConfigValue::Object(root) = value else {
            return figue::from_config_value(value);
        };
        let mut globals = root.clone();
        let command = globals
            .value
            .shift_remove("command")
            .filter(|entry| !matches!(entry, figue::ConfigValue::Null(_)))
            .map(|entry| figue::from_config_value::<CloudTerrastodonCommand>(&entry))
            .transpose()?;
        let global_args =
            figue::from_config_value::<GlobalArgs>(&figue::ConfigValue::Object(globals))?;
        Ok(Self {
            global_args,
            command,
        })
    }
}

impl<'a> Arbitrary<'a> for Cli {
    fn arbitrary(u: &mut arbitrary::Unstructured<'a>) -> arbitrary::Result<Self> {
        Ok(Self {
            global_args: GlobalArgs::arbitrary(u)?,
            command: Option::<CloudTerrastodonCommand>::arbitrary(u)?,
        })
    }
}
cloud_terrastodon_registry::register_thing!(Cli);
cloud_terrastodon_registry::register_arbitrary!(Cli);
impl Cli {
    pub async fn invoke(
        self,
        cancellation: &CancellationScope,
        executor: &CloudTerrastodonExecutor,
        log_capture: Option<LogBuffer>,
    ) -> eyre::Result<CliOutput> {
        // Keep command and interactive-menu futures out of this outer future's
        // inline state; nested debug poll frames otherwise exhaust small stacks.
        match self.command {
            Some(cmd) => Box::pin(cmd.invoke(cancellation, executor, log_capture)).await,
            None => {
                Box::pin(menu_loop(executor)).await?;
                Ok(CliOutput::none())
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use cloud_terrastodon_shell::AgentApprovalRule;
    use cloud_terrastodon_shell::AgentApprovalStore;
    use cloud_terrastodon_shell::AgentShellCommand;
    use cloud_terrastodon_shell::CloudTerrastodonShellExpression;
    use cloud_terrastodon_shell::SafetyCommand;
    use cloud_terrastodon_shell::SafetyRuleAddArgs;
    use cloud_terrastodon_shell::SafetyRuleCommand;

    #[test]
    fn rule_test_preserves_underlying_command_arguments() -> eyre::Result<()> {
        let command = [
            "az",
            "resource-group",
            "list",
            "--account",
            "personal account",
            "--tenant",
            "personal",
            "|",
            "select",
            "name, location",
        ];
        let argv = ["safety", "rule", "test", "--"]
            .into_iter()
            .chain(command)
            .collect::<Vec<_>>();
        let parsed: Cli = figue::from_slice(&argv).into_result()?.get();
        let Some(CloudTerrastodonCommand::Safety(safety)) = parsed.command else {
            panic!("expected the safety command");
        };
        let SafetyCommand::Rule(rule) = safety.command else {
            panic!("expected the rule command");
        };
        let SafetyRuleCommand::Test(args) = rule.command else {
            panic!("expected the rule test command");
        };
        assert_eq!(args.arguments, command);
        Ok(())
    }

    #[test]
    fn rule_test_accepts_preview_rule_through_registered_cli() -> eyre::Result<()> {
        let app = cloud_terrastodon_app::App::new("cloud_terrastodon", "test");
        for argv in [
            vec![
                "safety",
                "rule",
                "test",
                "--preview-rule",
                "if { $request | is Execution } { permit }",
                "--",
                "echo",
                "hi",
            ],
            vec![
                "safety",
                "rule",
                "test",
                "--preview-rule",
                "if { $request | is Execution } { permit }",
                "echo hi",
            ],
        ] {
            let parsed = app
                .parse_registered_from::<Cli>(argv)?
                .into_result()
                .map_err(|error| eyre::eyre!("parse_registered_from failed: {error:?}"))?
                .get();
            let Some(CloudTerrastodonCommand::Safety(safety)) = parsed.host.command else {
                eyre::bail!("expected the safety command");
            };
            let SafetyCommand::Rule(rule) = safety.command else {
                eyre::bail!("expected the rule command");
            };
            let SafetyRuleCommand::Test(args) = rule.command else {
                eyre::bail!("expected the rule test command");
            };
            assert_eq!(
                args.preview_rule
                    .as_ref()
                    .map(cloud_terrastodon_shell::ShellRuleExpression::as_str),
                Some("if { $request | is Execution } { permit }")
            );
        }

        // Invalid proxy values under host subcommands must surface their real
        // validation error instead of `missing field 0` or silently defaulting.
        for (argv, forbidden, expected_fragment) in [
            (
                vec![
                    "safety",
                    "rule",
                    "test",
                    "--preview-rule",
                    "if { ... } { permit }",
                    "--",
                    "echo",
                    "hi",
                ],
                "missing field",
                "validating shell rule expression",
            ),
            (
                vec![
                    "safety",
                    "rule",
                    "add",
                    "--expression",
                    "if { ... } { permit }",
                ],
                "missing field",
                "validating shell rule expression",
            ),
            (
                vec![
                    "safety",
                    "rule",
                    "add",
                    "--id",
                    "INVALID!",
                    "--expression",
                    "if { value true } { permit }",
                ],
                "missing field",
                "rule IDs must start with a lowercase letter or digit",
            ),
            (
                vec![
                    "safety",
                    "rule",
                    "test",
                    "--profile",
                    "bad!",
                    "--",
                    "echo",
                    "hi",
                ],
                "missing field",
                "command profile ID",
            ),
        ] {
            let error = app
                .parse_registered_from::<Cli>(argv.clone())?
                .into_result()
                .expect_err(&format!("expected invalid arguments to fail: {argv:?}"));
            let rendered = format!("{error}");
            assert!(
                !rendered.contains(forbidden),
                "unexpected deferred-proxy error for {argv:?}: {rendered}"
            );
            assert!(
                rendered.contains(expected_fragment),
                "expected {expected_fragment:?} in error for {argv:?}: {rendered}"
            );
        }
        Ok(())
    }

    #[test]
    fn primary_cli_routes_share_shell_invocations_and_saved_rules() -> eyre::Result<()> {
        let directory = tempfile::tempdir()?;
        let store = AgentApprovalStore::new(directory.path().to_path_buf());
        for (alias, spellings, args) in [
            (
                "azdo org list",
                &["az dev-ops org list", "azure-dev-ops organization list"][..],
                "",
            ),
            (
                "azdo org show",
                &["az dev-ops org show", "azure-dev-ops organization show"][..],
                "example-org --require-tenant",
            ),
            (
                "azdo work-item show",
                &["az dev-ops work-item show", "azure-dev-ops work-item show"][..],
                "42 --org example-org --project Example",
            ),
            (
                "azdo project list",
                &["az dev-ops project list", "azure-dev-ops project list"][..],
                "--org example-org",
            ),
            (
                "azdo project show",
                &["az dev-ops project show", "azure-dev-ops project show"][..],
                "Example --org example-org",
            ),
            (
                "azdo org group list",
                &[
                    "az dev-ops org group list",
                    "azure-dev-ops organization group list",
                ][..],
                "--org example-org",
            ),
            (
                "azdo org group show",
                &[
                    "az dev-ops org group show",
                    "azure-dev-ops organization group show",
                ][..],
                "vssgp.admin-1 --org example-org",
            ),
            (
                "azdo org group member list",
                &[
                    "az dev-ops org group member list",
                    "azure-dev-ops organization group member list",
                ][..],
                "vssgp.admin-1 --org example-org",
            ),
            (
                "azdo project team list",
                &[
                    "az dev-ops project team list",
                    "azure-dev-ops project team list",
                    "azdo team list",
                    "az dev-ops team list",
                    "azure-dev-ops team list",
                ][..],
                "--org example-org --project Example",
            ),
            (
                "azdo project group list",
                &[
                    "az dev-ops project group list",
                    "azure-dev-ops project group list",
                    "azdo group list",
                    "az dev-ops group list",
                    "azure-dev-ops group list",
                ][..],
                "--org example-org --project Example",
            ),
            (
                "azdo project group show",
                &[
                    "az dev-ops project group show",
                    "azure-dev-ops project group show",
                    "azdo group show",
                    "az dev-ops group show",
                ][..],
                "Contributors --org example-org --project Example",
            ),
            (
                "azdo project group member list",
                &[
                    "az dev-ops project group member list",
                    "azure-dev-ops project group member list",
                    "azdo group member list",
                    "az dev-ops group member list",
                ][..],
                "Contributors --org example-org --project Example",
            ),
        ] {
            let terminal_args = alias
                .split_whitespace()
                .chain(args.split_whitespace())
                .collect::<Vec<_>>();
            let mounted = parse_cli(&terminal_args)
                .family
                .expect("expected the Azure DevOps mount");
            assert_eq!(mounted.name(), "azure-dev-ops");
            assert!(mounted.peek().get::<AzureDevOpsArgs>().is_ok());
            let leaf = mounted.registered_leaf()?.expect("expected a shared leaf");
            assert!(
                leaf.peek()
                    .shape()
                    .is_shape(AgentShellCommand::resolve(alias)?.registration.shape)
            );
            let rule = figue::from_slice::<SafetyRuleAddArgs>(&[
                "--command",
                alias,
                "--exact-arguments",
                args,
                "--action",
                "deny",
            ])
            .into_result()?
            .get()
            .into_shell_rule()?;
            let saved = store.propose_shell_rule(None, rule, None)?;
            store.review_rule(&saved.id, saved.current.revision, true)?;
            let policy = store.load()?;
            let command = AgentShellCommand::resolve(alias)?;
            for spelling in spellings {
                assert!(std::ptr::eq(command, AgentShellCommand::resolve(spelling)?));
                let expression: CloudTerrastodonShellExpression =
                    format!("{spelling} {args}").parse()?;
                let evaluated = expression.approval_evaluations(&policy)?;
                assert_eq!(
                    evaluated[0].evaluation.effective_rule,
                    AgentApprovalRule::Deny
                );

                // The shell can inspect the declared output before doing a read.
                let inspection: CloudTerrastodonShellExpression =
                    format!("{spelling} {args} | shape").parse()?;
                assert!(!inspection.review_read_only()?[0].will_execute);
            }
        }
        Ok(())
    }

    #[tokio::test]
    async fn group_list_operation_dispatches_from_terminal_and_shell() -> eyre::Result<()> {
        use cloud_terrastodon_auth_types::AuthenticationSelection;
        use cloud_terrastodon_auth_types::Authorization;
        use cloud_terrastodon_auth_types::AzureCredentialResource;
        use cloud_terrastodon_auth_types::AzureDevOpsAuthSelection;
        use cloud_terrastodon_azure::AzureTenantId;
        use cloud_terrastodon_azure_devops::AzureDevOpsOrganizationUrl;
        use cloud_terrastodon_azure_devops::AzureDevOpsProjectsListRequest;
        use cloud_terrastodon_cache::AuthPartition;
        use cloud_terrastodon_execution::AuthenticationProvider;
        use cloud_terrastodon_execution::ExecutionFuture;
        use cloud_terrastodon_execution::OperationAuthorizationDecision;
        use cloud_terrastodon_execution::OperationAuthorizationDecisionRequest;
        use cloud_terrastodon_execution::OperationAuthorizationDenyDetails;
        use cloud_terrastodon_execution::OperationAuthorizationPolicy;
        use cloud_terrastodon_execution::OperationAuthorizationScope;
        use cloud_terrastodon_registry::canonical_operation_name;
        use facet::Facet;
        use jiff::Timestamp;

        struct OfflineGroupAccount(AzureDevOpsAuthSelection);

        impl AuthenticationProvider for OfflineGroupAccount {
            fn resolve_azure_devops_authentication(
                &self,
                _organization: &AzureDevOpsOrganizationUrl,
                _tenant: Option<AzureTenantId>,
                _account: Option<&str>,
                source: AuthSource,
            ) -> eyre::Result<AzureDevOpsAuthSelection> {
                assert_eq!(source, AuthSource::PersonalAccessToken);
                Ok(self.0)
            }

            fn admit(&self, selection: &AuthenticationSelection) -> eyre::Result<AuthPartition> {
                assert_eq!(*selection, self.0.into());
                AuthPartition::new("offline-group-account")
            }

            fn authorization<'a>(
                &'a self,
                selection: &'a AuthenticationSelection,
                _resource: AzureCredentialResource,
                _executor: &'a CloudTerrastodonExecutor,
            ) -> ExecutionFuture<'a, Authorization> {
                assert_eq!(*selection, self.0.into());
                Box::pin(async { Err(eyre::eyre!("offline group-list credential boundary")) })
            }
        }

        struct DenyInventory;

        impl OperationAuthorizationPolicy for DenyInventory {
            fn evaluate<'a>(
                &'a self,
                request: &'a OperationAuthorizationDecisionRequest,
            ) -> ExecutionFuture<'a, OperationAuthorizationDecision> {
                self.preview(request)
            }

            fn preview<'a>(
                &'a self,
                request: &'a OperationAuthorizationDecisionRequest,
            ) -> ExecutionFuture<'a, OperationAuthorizationDecision> {
                Box::pin(async move {
                    if request.operation
                        == canonical_operation_name(
                            AzureDevOpsProjectsListRequest::<'static>::SHAPE,
                        )
                    {
                        let org_url = request
                            .canonical_arguments
                            .as_ref()
                            .and_then(|args| args.as_value().as_object())
                            .and_then(|object| object.get("org_url"))
                            .and_then(|value| value.as_string())
                            .map(|value| value.as_str());
                        assert_eq!(org_url, Some("https://dev.azure.com/example"));
                        assert!(
                            request
                                .subspace_snapshot
                                .as_ref()
                                .expect("child invocation snapshot")
                                .is_read_only()
                        );
                        return Ok(OperationAuthorizationDecision::Deny(
                            OperationAuthorizationDenyDetails {
                                decided_at: Timestamp::now(),
                                operation: request.operation.clone(),
                                reason: "inventory denied by reflected call policy".to_owned(),
                                scope: OperationAuthorizationScope::Global,
                                rule_id: Some("test:deny-inventory".to_owned()),
                                rule_definition: None,
                            },
                        ));
                    }
                    Ok(OperationAuthorizationDecision::Abstain)
                })
            }
        }

        let command = concat!(
            "azdo group list --org example --project Example --no-cache ",
            "--auth-source pat --account 22222222-2222-2222-2222-222222222222"
        );
        let family = parse_cli(&command.split_whitespace().collect::<Vec<_>>())
            .family
            .expect("group list has a registered CLI family");
        let expression: CloudTerrastodonShellExpression = command.parse()?;
        let directory = tempfile::tempdir()?;
        let store = AgentApprovalStore::new(directory.path().to_path_buf());
        CancellationToken::new()
            .with_async_scope(async |scope| {
                let executor = CloudTerrastodonExecutor::new(
                    WorkCache::temporary()?,
                    Arc::new(OfflineGroupAccount(
                        AzureDevOpsAuthSelection::PersonalAccessToken {
                            account_id: "22222222-2222-2222-2222-222222222222".parse()?,
                        },
                    )),
                    scope,
                );
                let terminal = family.invoke(&executor).await.unwrap_err();
                let shell = expression
                    .prepare(&executor)
                    .await?
                    .invoke_with_rule_store(&executor, &store)
                    .await
                    .unwrap_err();
                for error in [terminal, shell] {
                    assert!(
                        format!("{error:#}").contains("offline group-list credential boundary"),
                        "{error:#}"
                    );
                }
                let guarded = executor.with_authorization_policy(Arc::new(DenyInventory));
                let expression: CloudTerrastodonShellExpression = command.parse()?;
                let denied = expression
                    .prepare(&guarded)
                    .await?
                    .invoke_with_rule_store(&guarded, &store)
                    .await
                    .unwrap_err();
                assert!(
                    format!("{denied:#}").contains("inventory denied by reflected call policy")
                );

                let agent = executor.with_origin(ExecutionOrigin::Agent);
                let expression: CloudTerrastodonShellExpression =
                    "azdo group list --org example --project Example --auth-source pat".parse()?;
                let Err(denied) = expression.prepare(&agent).await else {
                    panic!("group list should require an explicit agent account")
                };
                assert!(format!("{denied:#}").contains("require an explicit --account"));
                Ok(())
            })
            .await
    }

    use crate::cli::azure::AzureArgs;
    use crate::cli::azure::azure_command_cli::AzureCommand;
    use crate::cli::azure::pim::AzurePimCommand;
    use crate::cli::azure::resource::AzureResourceCommand;
    use crate::cli::azure::subscription::AzureSubscriptionCommand;
    use crate::cli::azure_devops::AzureDevOpsArgs;
    use crate::cli::azure_devops::azure_devops_command_cli::AzureDevOpsCommand;
    use crate::cli::azure_devops::project::AzureDevOpsProjectCommand;
    use cloud_terrastodon_app::App;
    use cloud_terrastodon_app::OutputFormat;
    use cloud_terrastodon_app::ParsedCli;
    use cloud_terrastodon_app::RegisteredCliFamily;
    use cloud_terrastodon_auth::CloudTerrastodonAccountStore;
    use cloud_terrastodon_auth::CredentialAuthenticationProvider;
    use cloud_terrastodon_auth_types::AuthSource;
    use cloud_terrastodon_auth_types::CloudTerrastodonAccountCredential;
    use cloud_terrastodon_auth_types::CloudTerrastodonAccountScope;
    use cloud_terrastodon_cache::WorkCache;
    use cloud_terrastodon_command::CancellationToken;
    use cloud_terrastodon_execution::AnonymousAuthenticationProvider;
    use cloud_terrastodon_execution::ExecutionOrigin;
    use cloud_terrastodon_source_cli::SourceArgs;
    use std::sync::Arc;

    fn parse_cli(args: &[&str]) -> ParsedCli<Cli> {
        App::new("ct", "test")
            .parse_registered_from::<Cli>(args.iter().copied())
            .expect("expected a valid mounted CLI schema")
            .into_result()
            .expect("synthetic CLI arguments should parse")
            .get()
    }

    fn azure_args(cli: &ParsedCli<Cli>) -> &AzureArgs {
        let family = cli.family.as_ref().expect("expected a mounted CLI family");
        family
            .peek()
            .get::<AzureArgs>()
            .expect("expected the Azure family")
    }

    #[test]
    fn registered_cli_mounts_preserve_az_alias_global_flags_help_and_completions()
    -> eyre::Result<()> {
        let mounts = RegisteredCliFamily::catalogue()?;
        assert!(
            mounts
                .iter()
                .any(|(thing, mount)| thing.shape.is_shape(AzureArgs::SHAPE)
                    && mount.aliases.contains(&"az"))
        );
        assert!(mounts.iter().any(
            |(thing, mount)| thing.shape.is_shape(SourceArgs::SHAPE) && mount.name == "source"
        ));

        let app = App::new("ct", "test");
        let cli = app
            .parse_registered_from::<Cli>([
                "--debug",
                "az",
                "dev-ops",
                "org",
                "list",
                "--output-format",
                "json",
            ])?
            .into_result()?
            .get();
        assert!(cli.host.global_args.debug);
        assert_eq!(cli.host.global_args.output_format, Some(OutputFormat::Json));
        assert!(matches!(azure_args(&cli).command, AzureCommand::DevOps(_)));
        assert!(cli.host.command.is_none());
        let cli = parse_cli(&[]);
        assert!(cli.family.is_none() && cli.host.command.is_none());

        let Err(figue::DriverError::Help { text, .. }) =
            app.parse_registered_from::<Cli>(["--help"])?.into_result()
        else {
            panic!("expected root help");
        };
        assert!(text.contains("azure") && text.contains("source"), "{text}");
        let Err(figue::DriverError::Completions { script }) = app
            .parse_registered_from::<Cli>(["--completions", "bash"])?
            .into_result()
        else {
            panic!("expected Bash completions");
        };
        assert!(
            script.contains("azure") && script.contains("source"),
            "{script}"
        );
        Ok(())
    }

    #[tokio::test]
    async fn registered_source_hunt_runs_through_cli_and_shell() -> eyre::Result<()> {
        let directory = tempfile::tempdir()?;
        std::fs::write(directory.path().join("example.rs"), "fn main() {}")?;
        let path = directory
            .path()
            .to_str()
            .ok_or_else(|| eyre::eyre!("expected a UTF-8 temporary path"))?;
        let family = parse_cli(&["source", "hunt", path, "--no-progress"])
            .family
            .expect("expected the Source family");
        let leaf = family
            .registered_leaf()?
            .expect("expected the registered source hunt leaf");
        assert!(
            leaf.peek().shape().is_shape(
                AgentShellCommand::resolve("source hunt")?
                    .registration
                    .shape
            )
        );
        let shell_path = path.replace('\\', "/");
        let shell: CloudTerrastodonShellExpression =
            format!("source hunt '{shell_path}'").parse()?;
        CancellationToken::new()
            .with_async_scope(async |scope| {
                let executor = CloudTerrastodonExecutor::new(
                    WorkCache::temporary()?,
                    Arc::new(AnonymousAuthenticationProvider),
                    scope.clone(),
                );
                let terminal = family.invoke(&executor).await?;
                let report = terminal
                    .peek_facet()
                    .unwrap()
                    .into_struct()?
                    .field_by_name("files_scanned")?;
                assert_eq!(*report.get::<u64>()?, 1);
                let shell = shell
                    .prepare_read_only(&executor, None)
                    .await?
                    .invoke(&executor)
                    .await?;
                assert_eq!(
                    terminal.render(Some(OutputFormat::Json), false, &scope)?,
                    shell.render(Some(OutputFormat::Json), false, &scope)?,
                );
                let help: CloudTerrastodonShellExpression = "help source hunt".parse()?;
                let help = help
                    .invoke(&executor)
                    .await?
                    .render(Some(OutputFormat::Text), false, &scope)?
                    .unwrap();
                assert!(help.contains("source hunt"), "{help}");
                Ok(())
            })
            .await
    }

    #[tokio::test]
    async fn resource_list_resolves_an_account_without_a_tenant_flag() -> eyre::Result<()> {
        let cli = parse_cli(&["az", "resource", "list", "--account", "personal"]);
        let AzureCommand::Resource(resource) = &azure_args(&cli).command else {
            panic!("expected Azure resources");
        };
        let AzureResourceCommand::List(args) = &resource.command else {
            panic!("expected resource list");
        };
        CancellationToken::new()
            .with_async_scope(async |scope| {
                let directory = tempfile::tempdir()?;
                let store = CloudTerrastodonAccountStore::new(directory.path().join("accounts"))?;
                let tenant_id = "00000000-0000-0000-0000-000000000001".parse()?;
                let account = store
                    .add(
                        "personal".parse()?,
                        CloudTerrastodonAccountCredential::AzureCli { tenant_id },
                        &scope,
                    )
                    .await?;
                let executor = CloudTerrastodonExecutor::new(
                    WorkCache::temporary()?,
                    Arc::new(CredentialAuthenticationProvider::from_store(store)),
                    scope,
                );
                let selection = args.authentication.resolve(&executor).await?;
                assert_eq!(selection.account_id, account.id);
                assert_eq!(selection.tenant_id, tenant_id);

                let command: CloudTerrastodonShellExpression =
                    format!("az rg list --account personal --tenant {tenant_id}").parse()?;
                let agent = executor
                    .with_account_scope(CloudTerrastodonAccountScope::from(&account))
                    .with_origin(ExecutionOrigin::Agent);
                let plan = command.prepare_read_only(&agent, None).await?;
                let reviews = plan.stages();
                let [stage] = reviews.as_slice() else {
                    panic!("expected one Azure shell stage")
                };
                assert_eq!(stage.command, "azure resource-group list");
                let canonical = stage
                    .canonical_arguments
                    .as_ref()
                    .expect("expected pinned canonical agent arguments")
                    .to_json_string()?;
                assert!(canonical.contains(&account.id.to_string()));
                assert!(canonical.contains(&tenant_id.to_string()));
                Ok(())
            })
            .await
    }

    #[test]
    fn nested_devops_work_item_preserves_leaf_auth_and_tenant_selection() {
        let cli = parse_cli(&[
            "az",
            "devops",
            "work-item",
            "show",
            "--auth-source",
            "browser",
            "1",
            "--tenant",
            "synthetic-tenant",
            "--org",
            "synthetic",
            "--project",
            "Synthetic project",
        ]);
        let AzureCommand::DevOps(AzureDevOpsArgs {
            command: AzureDevOpsCommand::WorkItem(args),
        }) = &azure_args(&cli).command
        else {
            panic!("expected nested Azure DevOps work item command");
        };
        let azure_devops::work_item::AzureDevOpsWorkItemCommand::Show(args) = &args.command else {
            panic!("expected work item show");
        };
        assert_eq!(args.authentication.auth_source, AuthSource::Browser);
        assert_eq!(
            args.authentication.tenant.as_ref().unwrap().to_string(),
            "synthetic-tenant"
        );
        assert_eq!(args.organization.name(), "synthetic");
        assert_eq!(args.project.to_string(), "Synthetic project");
    }

    #[test]
    fn build_folder_dispatch_reports_auth_error_on_a_small_stack() -> eyre::Result<()> {
        let family = parse_cli(&[
            "az",
            "devops",
            "build",
            "definition",
            "folder",
            "list",
            "--org",
            "https://dev.azure.com/example",
            "--project",
            "offline-project",
            "--auth-source",
            "none",
        ])
        .family
        .expect("expected the Azure family");
        // Windows main normally has a 1 MiB stack. Leave room for application,
        // tracing, REST, and runtime frames by exercising dispatch with half that.
        std::thread::Builder::new()
            .stack_size(512 * 1024)
            .spawn(move || {
                // Disabled authentication must fail while configuring REST auth,
                // before credentials, cached output, or HTTP are accessed.
                let cancellation_token = CancellationToken::new();
                let runtime = tokio::runtime::Builder::new_current_thread()
                    .build()
                    .unwrap();
                let error = runtime
                    .block_on(Box::pin(cancellation_token.with_async_scope(
                        |cancellation| async move {
                            let root = tempfile::tempdir()?;
                            let executor = CloudTerrastodonExecutor::new(
                                cloud_terrastodon_cache::WorkCache::new(root.path())?,
                                std::sync::Arc::new(
                                    cloud_terrastodon_execution::AnonymousAuthenticationProvider,
                                ),
                                cancellation.clone(),
                            );
                            family.invoke(&executor).await
                        },
                    )))
                    .expect_err("disabled authentication should fail locally");
                assert!(error.chain().any(|cause| {
                    cause
                        .to_string()
                        .contains("authentication is disabled by auth source none")
                }));
            })?
            .join()
            .expect("command dispatch should fit on a small stack");
        Ok(())
    }

    #[test]
    fn subscription_list_parses_global_output_format_before_and_after_subcommands() {
        for arguments in [
            vec!["--output-format", "json", "az", "sub", "list"],
            vec!["az", "subscription", "list", "--output-format", "json"],
        ] {
            let cli = parse_cli(&arguments);
            assert_eq!(cli.host.global_args.output_format, Some(OutputFormat::Json));
            let AzureCommand::Subscription(subscription) = &azure_args(&cli).command else {
                panic!("expected subscription command");
            };
            let AzureSubscriptionCommand::List(list) = &subscription.command;
            assert!(list.tenant.is_none());
        }
    }

    #[test]
    fn subscription_list_parses_a_tenant_filter_and_explicit_text() {
        let cli = parse_cli(&[
            "az",
            "sub",
            "list",
            "--tenant",
            "agr",
            "--output-format",
            "text",
        ]);
        assert_eq!(cli.host.global_args.output_format, Some(OutputFormat::Text));
        let AzureCommand::Subscription(subscription) = &azure_args(&cli).command else {
            panic!("expected subscription command");
        };
        let AzureSubscriptionCommand::List(list) = &subscription.command;
        assert_eq!(list.tenant.as_ref().unwrap().to_string(), "agr");
    }

    #[test]
    fn shared_output_format_parses_for_existing_format_aware_commands() {
        for arguments in [
            vec![
                "rest",
                "--method",
                "GET",
                "--url",
                "https://example.com",
                "--output-format",
                "json",
            ],
            vec![
                "az",
                "entra",
                "group",
                "show",
                "--auth-source",
                "browser",
                "--group-id",
                "11111111-1111-1111-1111-111111111111",
                "--output",
                "text",
            ],
            vec![
                "az",
                "entra",
                "group",
                "show",
                "--auth-source",
                "browser",
                "--group-id",
                "11111111-1111-1111-1111-111111111111",
                "--output-format",
                "auto",
            ],
            vec!["az", "sub", "list", "--output-format", "facet-pretty"],
            vec![
                "rest",
                "--method",
                "GET",
                "--url",
                "https://example.com",
                "--output-format",
                "facet-pretty",
            ],
            vec![
                "az",
                "entra",
                "group",
                "show",
                "--auth-source",
                "browser",
                "--group-id",
                "11111111-1111-1111-1111-111111111111",
                "--output-format",
                "facet-pretty",
            ],
        ] {
            let cli = parse_cli(&arguments);
            assert!(cli.host.global_args.output_format.is_some());
        }
    }

    #[test]
    fn parses_the_linux_project_list_vertical_slice() {
        for flag in ["--organization", "--org"] {
            let cli = parse_cli(&["az", "devops", "project", "list", flag, "synthetic"]);
            let AzureCommand::DevOps(devops) = &azure_args(&cli).command else {
                panic!("expected the devops command alias");
            };
            let AzureDevOpsCommand::Project(project) = &devops.command else {
                panic!("expected the project command");
            };
            let AzureDevOpsProjectCommand::List(list) = &project.command else {
                panic!("expected the project list command");
            };
            assert_eq!(list.organization.name(), "synthetic");
        }
    }

    #[test]
    fn azure_devops_rest_accepts_canonical_organization_and_org_alias() {
        for flag in ["--organization", "--org"] {
            let cli = parse_cli(&[
                "az",
                "devops",
                "rest",
                "--method",
                "GET",
                "--url",
                "https://dev.azure.com/synthetic/_apis/projects",
                flag,
                "synthetic",
            ]);
            let AzureCommand::DevOps(devops) = &azure_args(&cli).command else {
                panic!("expected the devops command alias");
            };
            let AzureDevOpsCommand::Rest(rest) = &devops.command else {
                panic!("expected the devops rest command");
            };
            assert_eq!(rest.organization.name(), "synthetic");
        }
    }

    #[test]
    fn azure_do_alias_parses_license_entitlement_user_show_and_help() -> eyre::Result<()> {
        use cloud_terrastodon_azure_devops_cli::license_entitlement::user::AzureDevOpsLicenseEntitlementUserShowArgs;

        let mounted = parse_cli(&[
            "az",
            "do",
            "license-entitlement",
            "user",
            "show",
            "someone@example.invalid",
            "--organization",
            "synthetic",
        ])
        .family
        .expect("expected the azure mount");
        let leaf = mounted
            .registered_leaf()?
            .expect("expected license-entitlement user show leaf");
        let show = leaf
            .peek()
            .get::<AzureDevOpsLicenseEntitlementUserShowArgs>()?;
        assert_eq!(show.organization.name(), "synthetic");

        let help_expr: CloudTerrastodonShellExpression =
            "az do license-entitlement user help".parse()?;
        let help_stages = help_expr.review_read_only()?;
        assert_eq!(help_stages.len(), 1);
        assert_eq!(help_stages[0].command, "help");
        assert!(
            help_stages[0]
                .invocation
                .contains("license-entitlement user")
        );

        let show_expr: CloudTerrastodonShellExpression =
            "az do license-entitlement user show someone@example.invalid --organization synthetic"
                .parse()?;
        let show_stages = show_expr.review_read_only()?;
        assert_eq!(show_stages.len(), 1);
        assert_eq!(
            show_stages[0].command,
            "azure dev-ops license-entitlement user show"
        );
        Ok(())
    }

    #[test]
    fn parses_the_unauthenticated_pim_client_id_bootstrap() {
        let cli = parse_cli(&[
            "az",
            "pim",
            "setup",
            "--tenant",
            "agr",
            "--client-id",
            "11111111-1111-1111-1111-111111111111",
        ]);
        let AzureCommand::Pim(pim) = &azure_args(&cli).command else {
            panic!("expected the pim command");
        };
        let AzurePimCommand::Setup(setup) = &pim.command else {
            panic!("expected the setup command");
        };
        assert_eq!(
            setup.authentication.tenant.as_ref().unwrap().to_string(),
            "agr"
        );
        assert_eq!(
            setup.client_id.map(|client_id| client_id.to_string()),
            Some("11111111-1111-1111-1111-111111111111".to_string())
        );
    }

    #[tokio::test]
    async fn ollama_group_and_subcommand_help_render_formatted_figue_help() -> eyre::Result<()> {
        CancellationToken::new()
            .with_async_scope(async |scope| {
                let executor = CloudTerrastodonExecutor::new(
                    WorkCache::temporary()?,
                    Arc::new(AnonymousAuthenticationProvider),
                    scope.clone(),
                );

                // Warm once, then verify both group help (`ollama --help`) and leaf help
                // (`ollama run --help`) parse, default to Text format, render ANSI-styled
                // Figue documentation cleanly, and execute swiftly.
                for (command, expected_markers) in [
                    ("ollama --help", &["USAGE:", "run", "model", "server"][..]),
                    ("ollama -h", &["USAGE:", "run", "model", "server"][..]),
                    ("ollama help", &["USAGE:", "run", "model", "server"][..]),
                    ("help ollama", &["USAGE:", "run", "model", "server"][..]),
                    ("ollama model --help", &["USAGE:", "list"][..]),
                    ("ollama run --help", &["USAGE:", "<MODEL>", "--prompt"][..]),
                ] {
                    let stages = command
                        .parse::<CloudTerrastodonShellExpression>()?
                        .review_read_only()?;
                    assert_eq!(
                        stages.len(),
                        1,
                        "expected single help stage for {command:?}"
                    );
                    assert_eq!(stages[0].command, "help", "expected help for {command:?}");

                    let output = command
                        .parse::<CloudTerrastodonShellExpression>()?
                        .prepare_notebook(&executor)
                        .await?
                        .invoke(&executor)
                        .await?;
                    assert_eq!(
                        output.default_format(),
                        Some(OutputFormat::Text),
                        "expected {command:?} to default to Text presentation in Notebook"
                    );
                    let styled = output
                        .render_styled_preview(OutputFormat::Text, &scope)?
                        .ok_or_else(|| eyre::eyre!("missing styled help for {command:?}"))?;
                    assert!(
                        styled.contains("\x1b["),
                        "expected ANSI-styled Figue help for {command:?}:\n{styled}"
                    );
                    let plain = output
                        .render(Some(OutputFormat::Text), false, &scope)?
                        .ok_or_else(|| eyre::eyre!("missing plain help for {command:?}"))?;
                    assert!(
                        !plain.contains('\x1b'),
                        "plain help leaked ANSI for {command:?}:\n{plain}"
                    );
                    for marker in expected_markers {
                        assert!(
                            plain.contains(marker),
                            "expected {marker:?} in {command:?} output:\n{plain}"
                        );
                    }
                }

                // Subsequent execution of a simple help cell should be well under 1 second.
                let started = std::time::Instant::now();
                let fast: CloudTerrastodonShellExpression = "ollama --help".parse()?;
                let _ = fast
                    .prepare_notebook(&executor)
                    .await?
                    .invoke(&executor)
                    .await?
                    .render_styled_preview(OutputFormat::Text, &scope)?;
                assert!(
                    started.elapsed() < std::time::Duration::from_secs(1),
                    "cached ollama --help took {:?}",
                    started.elapsed()
                );
                eyre::Ok(())
            })
            .await
    }
}
