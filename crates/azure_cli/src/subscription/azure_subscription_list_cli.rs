use super::error_summary;
use cloud_terrastodon_app::CliOutput;
use cloud_terrastodon_auth_types::AuthSource;
use cloud_terrastodon_auth_types::AzureBearerAuthenticationSelection;
use cloud_terrastodon_azure::AzureSubscriptionListRequest;
use cloud_terrastodon_azure::AzureTenantAlias;
use cloud_terrastodon_azure::AzureTenantArgument;
use cloud_terrastodon_azure::AzureTenantArgumentExt;
use cloud_terrastodon_azure::AzureTenantDetailsRequest;
use cloud_terrastodon_azure::AzureTenantId;
use cloud_terrastodon_azure::Subscription;
use cloud_terrastodon_azure::get_tracked_tenant;
use cloud_terrastodon_azure::list_tracked_tenant_aliases_for;
use cloud_terrastodon_azure::list_tracked_tenants;
use cloud_terrastodon_cli_types::CloudTerrastodonAccountArgument;
use cloud_terrastodon_command::CancellationScope;
use cloud_terrastodon_execution::CloudTerrastodonExecutor;
use cloud_terrastodon_execution::ConcurrentIteratorExt;
use cloud_terrastodon_execution::ExecutableRequest;
use cloud_terrastodon_execution::ExecutionFuture;
use cloud_terrastodon_execution::Operation;
use cloud_terrastodon_execution::Peek;
use cloud_terrastodon_execution::action_subspace_ref;
use cloud_terrastodon_registry::ActionSubspaceSpec;
use cloud_terrastodon_registry::Effect;
use cloud_terrastodon_registry::SingleActionSubspace;
use color_eyre::owo_colors::OwoColorize;
use color_eyre::owo_colors::Stream;
use color_eyre::owo_colors::Style;
use eyre::Result;
use facet::Facet;
use facet::Shape;
use std::future::Future;
use std::io::IsTerminal;
use std::io::Write;
use std::sync::Arc;
use tracing::debug;

const MAX_CONCURRENT_TENANTS: usize = 4;

/// Arguments for listing Azure subscriptions across tracked tenants.
#[derive(Facet, Debug, Clone, Default)]
pub struct AzureSubscriptionListArgs {
    /// Tenant ID or tracked alias to query. Omit to use the selected account's
    /// tenant or list all tracked tenants.
    #[facet(figue::named)]
    pub tenant: Option<AzureTenantArgument<'static>>,
    /// Account ID or scoped alias; omission uses each tenant's configured account default.
    #[facet(figue::named)]
    pub account: Option<CloudTerrastodonAccountArgument>,
    /// Override each account's preferred authentication mechanism.
    #[facet(figue::named, default)]
    pub auth_source: AuthSource,
}

#[derive(Debug, Facet)]
struct TenantSubscriptions {
    tenant_id: AzureTenantId,
    tenant_name: Option<String>,
    tenant_aliases: Vec<AzureTenantAlias>,
    subscriptions: Vec<ListedSubscription>,
    /// Concise subscription/authentication failure; empty successful tenants have no error.
    error: Option<String>,
    /// Name/alias lookups may fail without preventing subscription enumeration.
    metadata_errors: Vec<String>,
}

#[derive(Debug, Facet)]
struct ListedSubscription {
    #[facet(flatten)]
    subscription: Arc<Subscription>,
    portal_url: String,
}

#[derive(Debug, Facet)]
#[facet(transparent)]
pub struct SubscriptionListOutput(Vec<TenantSubscriptions>);

impl Operation for AzureSubscriptionListArgs {
    type Subspace = SingleActionSubspace;
    type Output = SubscriptionListOutput;
    type Error = eyre::Report;

    const OPERATION_SHAPE: &'static Shape = Self::SHAPE;

    fn inspect_arguments<F, R>(&self, inspect: F) -> R
    where
        F: FnOnce(Peek<'_, '_>) -> R,
    {
        inspect(Peek::new(self))
    }

    fn subspace(&self) -> Self::Subspace {
        SingleActionSubspace::Default
    }

    fn subspace_spec(_subspace: Self::Subspace) -> ActionSubspaceSpec {
        ActionSubspaceSpec::new(
            &[Effect::Read],
            [
                action_subspace_ref::<AzureTenantDetailsRequest>(SingleActionSubspace::Default),
                action_subspace_ref::<AzureSubscriptionListRequest>(SingleActionSubspace::Default),
            ],
        )
    }

    fn validate(&self) -> Result<()> {
        eyre::ensure!(
            self.auth_source != AuthSource::None,
            "authentication is disabled by auth source none"
        );
        Ok(())
    }

    fn invoke<'a>(self, executor: CloudTerrastodonExecutor) -> ExecutionFuture<'a, Self::Output>
    where
        Self: 'a,
    {
        Box::pin(async move {
            let tenant_ids = match (&self.tenant, &self.account) {
                (Some(tenant), _) => vec![tenant.resolve(executor.cancellation()).await?],
                (None, Some(account)) => {
                    let authentication =
                        executor.resolve_azure_account_authentication(account, self.auth_source)?;
                    let tenant = fetch_tenant_subscriptions(
                        authentication.tenant_id,
                        Ok(authentication),
                        &executor,
                    )
                    .await;
                    return Ok(SubscriptionListOutput(vec![tenant]));
                }
                (None, None) => list_tracked_tenants().await?,
            };
            debug!(
                tenant_id_count = tenant_ids.len(),
                "Fetching subscriptions across Azure tenants"
            );
            let account = self.account.as_ref().map(ToString::to_string);
            let tenants = collect_tenants(tenant_ids, &executor, async |child, tenant_id| {
                let binding = child.resolve_azure_authentication(
                    tenant_id,
                    account.as_deref(),
                    self.auth_source,
                );
                fetch_tenant_subscriptions(tenant_id, binding, &child).await
            })
            .await?;
            Ok(SubscriptionListOutput(tenants))
        })
    }
}

impl AzureSubscriptionListArgs {
    pub async fn invoke(self, executor: &CloudTerrastodonExecutor) -> Result<CliOutput> {
        Ok(self.execute(executor).await?.into_cli_output())
    }
}

cloud_terrastodon_registry::register_thing!(AzureSubscriptionListArgs);
cloud_terrastodon_registry::register_operation!(
    AzureSubscriptionListArgs,
    cli {
        ask_by_default: true,
    },
);
cloud_terrastodon_app::register_cli_text_formatter!(
    AzureSubscriptionListArgs,
    SubscriptionListOutput,
    SubscriptionListOutput::write_text
);

/// Keep tenant requests bounded and preserve a deterministic order regardless
/// of which tenant finishes first.
async fn collect_tenants<F, Fut>(
    tenant_ids: Vec<AzureTenantId>,
    executor: &CloudTerrastodonExecutor,
    mut fetch: F,
) -> Result<Vec<TenantSubscriptions>>
where
    F: FnMut(CloudTerrastodonExecutor, AzureTenantId) -> Fut,
    Fut: Future<Output = TenantSubscriptions>,
{
    let mut tenants = tenant_ids
        .into_iter()
        .map_concurrent(
            executor,
            MAX_CONCURRENT_TENANTS.try_into()?,
            |child, tenant_id| {
                let request = fetch(child, tenant_id);
                // Per-tenant service errors are report data and must not cancel
                // other tenants. Scope cancellation still stops the collection.
                async move { eyre::Ok(request.await) }
            },
        )
        .await?;
    tenants.sort_by_key(|tenant| tenant.tenant_id);
    Ok(tenants)
}

async fn fetch_tenant_subscriptions(
    tenant_id: AzureTenantId,
    binding: Result<AzureBearerAuthenticationSelection>,
    executor: &CloudTerrastodonExecutor,
) -> TenantSubscriptions {
    let aliases = async {
        // A tenant selected by ID or by account may be untracked.
        if get_tracked_tenant(tenant_id).await?.is_none() {
            return Ok(Vec::new());
        }
        list_tracked_tenant_aliases_for(tenant_id).await
    };
    let authentication = match binding {
        Ok(context) => context,
        Err(error) => {
            return tenant_output(tenant_id, aliases.await, Ok(None), Err(error));
        }
    };
    let (aliases, details, subscriptions) = tokio::join!(
        aliases,
        async {
            AzureTenantDetailsRequest { authentication }
                .execute(executor)
                .await
                .map(|details| Some(details.display_name.clone()))
        },
        async {
            AzureSubscriptionListRequest { authentication }
                .execute(executor)
                .await
        },
    );
    tenant_output(tenant_id, aliases, details, subscriptions)
}

fn tenant_output(
    tenant_id: AzureTenantId,
    aliases: Result<Vec<AzureTenantAlias>>,
    name: Result<Option<String>>,
    subscriptions: Result<Vec<Arc<Subscription>>>,
) -> TenantSubscriptions {
    let mut metadata_errors = Vec::new();
    let mut tenant_aliases = match aliases {
        Ok(aliases) => aliases,
        Err(error) => {
            debug!(error = ?error, %tenant_id, "Tenant aliases lookup failed");
            metadata_errors.push(format!(
                "Tenant aliases unavailable: {}",
                error_summary::summarize(&error)
            ));
            Vec::new()
        }
    };
    tenant_aliases.sort();
    tenant_aliases.dedup();
    let tenant_name = match name {
        Ok(name) => name,
        Err(error) => {
            debug!(error = ?error, %tenant_id, "Tenant name lookup failed");
            metadata_errors.push(format!(
                "Tenant name unavailable: {}",
                error_summary::summarize(&error)
            ));
            None
        }
    };
    let (mut subscriptions, error) = match subscriptions {
        Ok(subscriptions) => (subscriptions, None),
        Err(error) => {
            debug!(error = ?error, %tenant_id, "Subscription lookup failed");
            (Vec::new(), Some(error_summary::summarize(&error)))
        }
    };
    subscriptions.sort_by(|left, right| {
        left.name
            .to_ascii_lowercase()
            .cmp(&right.name.to_ascii_lowercase())
            .then_with(|| left.id.cmp(&right.id))
    });
    let subscriptions = subscriptions
        .into_iter()
        .map(|subscription| ListedSubscription {
            portal_url: format!(
                "https://portal.azure.com/#@{tenant_id}/resource/subscriptions/{}/overview",
                subscription.id
            ),
            subscription,
        })
        .collect();
    TenantSubscriptions {
        tenant_id,
        tenant_name,
        tenant_aliases,
        subscriptions,
        error,
        metadata_errors,
    }
}

impl SubscriptionListOutput {
    fn into_cli_output(self) -> CliOutput {
        CliOutput::facet_with_text(self, Self::write_text)
    }

    fn write_text(&self, writer: &mut dyn Write, cancellation: &CancellationScope) -> Result<()> {
        if self.0.is_empty() {
            writeln!(
                writer,
                "No tracked Azure tenants. Add one with `cloud_terrastodon az tenant add <tenant-id>` or discover them with `cloud_terrastodon az tenant discover`."
            )?;
            return Ok(());
        }
        for (index, tenant) in self.0.iter().enumerate() {
            cancellation.bail_if_cancelled()?;
            if index > 0 {
                writeln!(writer)?;
            }
            let name = terminal_text(
                tenant
                    .tenant_name
                    .as_deref()
                    .unwrap_or("(name unavailable)"),
            );
            let id = tenant.tenant_id.to_string();
            let aliases = if tenant.tenant_aliases.is_empty() {
                "(none)".to_owned()
            } else {
                tenant
                    .tenant_aliases
                    .iter()
                    .map(ToString::to_string)
                    .collect::<Vec<_>>()
                    .join(", ")
            };
            writeln!(
                writer,
                "{} {}  {}  aliases: {}",
                "Tenant".if_supports_color(Stream::Stdout, |text| text
                    .style(Style::new().cyan().bold())),
                name.if_supports_color(Stream::Stdout, |text| text
                    .style(Style::new().cyan().bold())),
                id.if_supports_color(Stream::Stdout, |text| text.dimmed()),
                aliases.if_supports_color(Stream::Stdout, |text| text.magenta())
            )?;
            for error in &tenant.metadata_errors {
                cancellation.bail_if_cancelled()?;
                // The name and subscriptions may both fail on the same token.
                // The header already identifies the missing name.
                if error.strip_prefix("Tenant name unavailable: ") == tenant.error.as_deref()
                    && tenant.error.is_some()
                {
                    continue;
                }
                let error = terminal_text(error);
                writeln!(
                    writer,
                    "  │  {}",
                    error.if_supports_color(Stream::Stdout, |text| text.yellow())
                )?;
            }
            if let Some(error) = &tenant.error {
                let message = format!("Unable to list subscriptions: {}", terminal_text(error));
                writeln!(
                    writer,
                    "  └─ {}",
                    message.if_supports_color(Stream::Stdout, |text| text.yellow())
                )?;
            } else if tenant.subscriptions.is_empty() {
                writeln!(writer, "  └─ No subscriptions found.")?;
            } else {
                for (index, listed) in tenant.subscriptions.iter().enumerate() {
                    cancellation.bail_if_cancelled()?;
                    let branch = if index + 1 == tenant.subscriptions.len() {
                        "└─"
                    } else {
                        "├─"
                    };
                    let name = terminal_text(&listed.subscription.name);
                    let id = listed.subscription.id.to_string();
                    let link = if std::io::stdout().is_terminal() {
                        terminal_link("Azure portal", &listed.portal_url)
                    } else {
                        listed.portal_url.clone()
                    };
                    writeln!(
                        writer,
                        "  {} {}  {}  {}",
                        branch.if_supports_color(Stream::Stdout, |text| text.dimmed()),
                        id.if_supports_color(Stream::Stdout, |text| text.green()),
                        name.if_supports_color(Stream::Stdout, |text| text.bold()),
                        link.if_supports_color(Stream::Stdout, |text| text
                            .style(Style::new().bright_blue().underline()))
                    )?;
                }
            }
        }
        Ok(())
    }
}

/// Cloud names and errors are untrusted terminal text, including in OSC labels.
fn terminal_text(text: &str) -> String {
    text.chars()
        .map(|ch| if ch.is_control() { ' ' } else { ch })
        .collect()
}

fn terminal_link(label: &str, url: &str) -> String {
    format!("\x1b]8;;{url}\x1b\\{label}\x1b]8;;\x1b\\")
}

#[cfg(test)]
mod tests {
    use super::*;
    use cloud_terrastodon_app::OutputFormat;
    use cloud_terrastodon_cache::WorkCache;
    use cloud_terrastodon_command::CancellationToken;
    use cloud_terrastodon_execution::UnreachableAuthenticationProvider;
    use facet::Facet;
    use facet_value::Value;
    use std::sync::atomic::AtomicUsize;
    use std::sync::atomic::Ordering;

    fn render_text(output: SubscriptionListOutput, cancellation: &CancellationScope) -> String {
        output
            .into_cli_output()
            .render(Some(OutputFormat::Text), false, cancellation)
            .unwrap()
            .unwrap()
    }

    fn subscription(tenant_id: AzureTenantId, name: &str, id: &str) -> Arc<Subscription> {
        facet_json::from_str(&format!(
            r#"{{"id":"{id}","name":"{name}","tenant_id":"{tenant_id}","management_group_ancestors_chain":[],"tags":{{"team":"cloud"}}}}"#
        )).unwrap()
    }

    fn example_output() -> SubscriptionListOutput {
        let tenant_id = "11111111-1111-1111-1111-111111111111".parse().unwrap();
        let subscriptions = vec![subscription(
            tenant_id,
            "Production",
            "22222222-2222-2222-2222-222222222222",
        )];
        SubscriptionListOutput(vec![tenant_output(
            tenant_id,
            Ok(vec!["prod".parse().unwrap(), "cloud".parse().unwrap()]),
            Ok(Some("Contoso".to_owned())),
            Ok(subscriptions),
        )])
    }

    #[derive(Debug, Facet)]
    struct ParseArgs {
        #[facet(flatten, default)]
        args: AzureSubscriptionListArgs,
    }

    fn parse_args(arguments: &[&str]) -> ParseArgs {
        let config = figue::builder::<ParseArgs>()
            .unwrap()
            .cli(|cli| {
                cli.args_os(
                    arguments
                        .iter()
                        .map(|argument| std::ffi::OsString::from(*argument)),
                )
                .strict()
            })
            .build();
        figue::Driver::new(config)
            .run()
            .into_result()
            .unwrap()
            .value
    }

    #[test]
    fn omitted_tenant_selects_all_and_explicit_tenant_preserves_alias_selector() {
        let all = parse_args(&[]);
        assert!(all.args.tenant.is_none());
        let filtered = parse_args(&["--tenant", "prod"]);
        assert_eq!(
            filtered
                .args
                .tenant
                .map(|tenant| tenant.to_string())
                .as_deref(),
            Some("prod")
        );
    }

    #[test]
    fn text_shows_tenant_metadata_subscriptions_and_portal_destination() {
        CancellationToken::new().with_scope(|cancellation| {
            let output = example_output()
                .into_cli_output()
                .render(Some(OutputFormat::Text), true, &cancellation)
                .unwrap()
                .unwrap();
            assert!(output.contains("Contoso"));
            assert!(output.contains("11111111-1111-1111-1111-111111111111"));
            assert!(output.contains("cloud, prod"));
            assert!(output.contains("22222222-2222-2222-2222-222222222222"));
            assert!(output.contains("Production"));
            let destination = "https://portal.azure.com/#@11111111-1111-1111-1111-111111111111/resource/subscriptions/22222222-2222-2222-2222-222222222222/overview";
            assert!(output.contains(destination));
            eyre::Ok(())
        }).unwrap();
    }

    #[test]
    fn piped_text_has_visible_portal_url() {
        CancellationToken::new()
            .with_scope(|cancellation| {
                let output = example_output()
                    .into_cli_output()
                    .render(Some(OutputFormat::Text), false, &cancellation)
                    .unwrap()
                    .unwrap();
                assert!(output.contains("https://portal.azure.com/#@"));
                assert!(!output.contains("\x1b]8;;"));
                eyre::Ok(())
            })
            .unwrap();
    }

    #[test]
    fn facet_pretty_shows_underlying_tenant_data_without_custom_terminal_links() {
        CancellationToken::new()
            .with_scope(|cancellation| {
                for terminal in [true, false] {
                    let output = example_output()
                        .into_cli_output()
                        .render(Some(OutputFormat::FacetPretty), terminal, &cancellation)
                        .unwrap()
                        .unwrap();
                    assert!(output.contains("tenant_name"), "{output}");
                    assert!(output.contains("tenant_aliases"), "{output}");
                    assert!(output.contains("portal_url"), "{output}");
                    assert!(output.contains("Contoso"), "{output}");
                    assert!(output.contains("Production"), "{output}");
                    assert!(!output.contains("\x1b]8;;"), "{output}");
                }
                eyre::Ok(())
            })
            .unwrap();
    }

    #[test]
    fn json_keeps_subscription_details_tenant_metadata_and_portal_url() {
        CancellationToken::new()
            .with_scope(|cancellation| {
                let output = example_output()
                    .into_cli_output()
                    .render(Some(OutputFormat::Json), true, &cancellation)
                    .unwrap()
                    .unwrap();
                let output: Vec<Value> = facet_json::from_str(&output).unwrap();
                let tenant = output[0].as_object().unwrap();
                let subscription = tenant["subscriptions"].as_array().unwrap()[0]
                    .as_object()
                    .unwrap();
                assert_eq!(tenant["tenant_name"], Value::from("Contoso"));
                assert_eq!(
                    tenant["tenant_aliases"].as_array().unwrap().as_slice(),
                    [Value::from("cloud"), Value::from("prod")]
                );
                assert!(tenant.get("error").is_none_or(Value::is_null));
                assert_eq!(
                    subscription["id"],
                    Value::from("22222222-2222-2222-2222-222222222222")
                );
                assert_eq!(
                    subscription["tags"].as_object().unwrap()["team"],
                    Value::from("cloud")
                );
                assert!(
                    subscription["portal_url"]
                        .as_string()
                        .unwrap()
                        .as_str()
                        .ends_with("/overview")
                );
                eyre::Ok(())
            })
            .unwrap();
    }

    #[test]
    fn name_or_alias_lookup_failure_does_not_hide_subscriptions() {
        CancellationToken::new()
            .with_scope(|cancellation| {
                let tenant_id = "11111111-1111-1111-1111-111111111111".parse().unwrap();
                let tenant = tenant_output(
                    tenant_id,
                    Err(eyre::eyre!("aliases file unreadable")),
                    Err(eyre::eyre!("Graph access denied")),
                    Ok(vec![subscription(
                        tenant_id,
                        "Production",
                        "22222222-2222-2222-2222-222222222222",
                    )]),
                );
                assert_eq!(tenant.subscriptions.len(), 1);
                assert!(tenant.error.is_none());
                assert!(tenant.tenant_name.is_none());
                assert_eq!(tenant.metadata_errors.len(), 2);
                let text = render_text(SubscriptionListOutput(vec![tenant]), &cancellation);
                assert!(text.contains("Tenant aliases unavailable: aliases file unreadable"));
                assert!(text.contains("Tenant name unavailable: Graph access denied"));
                assert!(text.contains("Production"));
                eyre::Ok(())
            })
            .unwrap();
    }

    #[test]
    fn repeated_cli_auth_failures_show_one_concise_message_and_keep_json_errors_usable() {
        CancellationToken::new().with_scope(|cancellation| {
            fn cli_error(context: &str) -> eyre::Report {
                eyre::Report::new(cloud_terrastodon_command::CommandOutput {
                    status: 1,
                    stdout: "".into(),
                    stderr: concat!(
                        "DEBUG: cli.knack.cli: synthetic command arguments\n",
                        "DEBUG: cli.azure.cli.core.azclierror: Traceback (most recent call last):\n",
                        "  File synthetic.py, line 42\n",
                        "ERROR: cli.azure.cli.core.azclierror: No subscription found. Run 'az account set' to select a subscription.\n",
                        "ERROR: az_command_data_logger: No subscription found. Run 'az account set' to select a subscription.\n",
                        "INFO: cli.__main__: synthetic command finished\n",
                    ).into(),
                }).wrap_err(context.to_owned())
            }

            let tenant = tenant_output(
                "11111111-1111-1111-1111-111111111111".parse().unwrap(),
                Ok(vec!["example".parse().unwrap()]),
                Err(cli_error("Fetching synthetic Graph name failed")),
                Err(cli_error("Fetching synthetic ARM subscriptions failed")),
            );
            let output = SubscriptionListOutput(vec![tenant]).into_cli_output();
            let message = "No subscription found. Run 'az account set' to select a subscription.";
            for terminal in [true, false] {
                let text = output
                    .render(Some(OutputFormat::Text), terminal, &cancellation)
                    .unwrap()
                    .unwrap();
                assert_eq!(text.matches(message).count(), 1);
                assert!(text.contains("Unable to list subscriptions:"));
                assert!(!text.contains("Tenant name unavailable:"));
                assert!(!text.contains("DEBUG:"));
                assert!(!text.contains("Traceback"));
                assert!(!text.contains("synthetic.py"));
                assert_eq!(text.lines().count(), 2);
            }
            let json = output
                .render(Some(OutputFormat::Json), false, &cancellation)
                .unwrap()
                .unwrap();
            let json: Vec<Value> = facet_json::from_str(&json).unwrap();
            let tenant = json[0].as_object().unwrap();
            assert_eq!(tenant["error"], Value::from(message));
            assert_eq!(
                tenant["metadata_errors"].as_array().unwrap()[0],
                Value::from(format!("Tenant name unavailable: {message}"))
            );
            eyre::Ok(())
        }).unwrap();
    }

    #[test]
    fn distinct_metadata_errors_remain_visible_beside_a_subscription_failure() {
        CancellationToken::new()
            .with_scope(|cancellation| {
                let tenant = tenant_output(
                    "11111111-1111-1111-1111-111111111111".parse().unwrap(),
                    Err(eyre::eyre!("Local aliases are unavailable")),
                    Err(eyre::eyre!("Graph permission denied").wrap_err("Fetching tenant name")),
                    Err(eyre::eyre!("Subscription request was throttled").wrap_err("Querying ARM")),
                );
                let text = render_text(SubscriptionListOutput(vec![tenant]), &cancellation);
                assert!(text.contains("Tenant aliases unavailable: Local aliases are unavailable"));
                assert!(text.contains("Tenant name unavailable: Graph permission denied"));
                assert!(
                    text.contains(
                        "Unable to list subscriptions: Subscription request was throttled"
                    )
                );
                assert!(!text.contains("Fetching tenant name"));
                assert!(!text.contains("Querying ARM"));
                eyre::Ok(())
            })
            .unwrap();
    }

    #[tokio::test]
    async fn failed_and_empty_tenants_survive_collection_beside_successful_tenants() {
        let ids: Vec<AzureTenantId> = [
            "33333333-3333-3333-3333-333333333333",
            "22222222-2222-2222-2222-222222222222",
            "11111111-1111-1111-1111-111111111111",
            "44444444-4444-4444-4444-444444444444",
            "55555555-5555-5555-5555-555555555555",
            "66666666-6666-6666-6666-666666666666",
            "77777777-7777-7777-7777-777777777777",
        ]
        .into_iter()
        .map(|id| id.parse().unwrap())
        .collect();
        let failed_id = ids[0];
        let empty_id = ids[1];
        let tenants = CancellationToken::new()
            .with_async_scope(|cancellation| async move {
                let executor = CloudTerrastodonExecutor::new(
                    WorkCache::temporary()?,
                    Arc::new(UnreachableAuthenticationProvider),
                    cancellation,
                );
                let active = AtomicUsize::new(0);
                let peak = AtomicUsize::new(0);
                let tenants = collect_tenants(ids, &executor, async |_, tenant_id| {
                    let concurrent = active.fetch_add(1, Ordering::Relaxed) + 1;
                    peak.fetch_max(concurrent, Ordering::Relaxed);
                    tokio::task::yield_now().await;
                    let subscriptions = if tenant_id == failed_id {
                        Err(eyre::eyre!("Authentication expired; run az login"))
                    } else if tenant_id == empty_id {
                        Ok(Vec::new())
                    } else {
                        Ok(vec![subscription(
                            tenant_id,
                            "Production",
                            "aaaaaaaa-aaaa-aaaa-aaaa-aaaaaaaaaaaa",
                        )])
                    };
                    active.fetch_sub(1, Ordering::Relaxed);
                    tenant_output(
                        tenant_id,
                        Ok(Vec::new()),
                        Ok(Some("Contoso".to_owned())),
                        subscriptions,
                    )
                })
                .await?;
                assert_eq!(active.load(Ordering::Relaxed), 0);
                assert_eq!(peak.load(Ordering::Relaxed), 4);
                eyre::Ok(tenants)
            })
            .await
            .unwrap();
        assert_eq!(tenants.len(), 7);
        assert_eq!(tenants[0].subscriptions.len(), 1);
        assert_eq!(tenants[6].subscriptions.len(), 1);
        assert!(tenants[1].error.is_none());
        assert!(tenants[1].subscriptions.is_empty());
        assert!(
            tenants[2]
                .error
                .as_deref()
                .unwrap()
                .contains("Authentication expired")
        );
        CancellationToken::new()
            .with_scope(|cancellation| {
                let output = SubscriptionListOutput(tenants).into_cli_output();
                let json: Vec<Value> = facet_json::from_str(
                    &output
                        .render(Some(OutputFormat::Json), false, &cancellation)
                        .unwrap()
                        .unwrap(),
                )
                .unwrap();
                let empty_tenant = json[1].as_object().unwrap();
                assert!(empty_tenant["subscriptions"].as_array().unwrap().is_empty());
                assert!(empty_tenant.get("error").is_none_or(Value::is_null));
                assert!(
                    json[2].as_object().unwrap()["error"]
                        .as_string()
                        .unwrap()
                        .as_str()
                        .contains("Authentication expired")
                );
                let text = output
                    .render(Some(OutputFormat::Text), false, &cancellation)
                    .unwrap()
                    .unwrap();
                assert!(text.contains("Production"));
                assert!(text.contains("No subscriptions found."));
                assert!(text.contains("Unable to list subscriptions: Authentication expired"));
                eyre::Ok(())
            })
            .unwrap();
    }

    #[test]
    fn empty_tracking_is_actionable_and_terminal_control_characters_are_neutralized() {
        CancellationToken::new()
            .with_scope(|cancellation| {
                let output = render_text(SubscriptionListOutput(Vec::new()), &cancellation);
                assert!(output.contains("cloud_terrastodon az tenant discover"));
                assert!(output.contains("cloud_terrastodon az tenant add"));
                let mut output = example_output();
                output.0[0].tenant_name = Some("Contoso\n\x1b]8;;bad\x07".to_owned());
                let text = render_text(output, &cancellation);
                assert!(!text.contains("\x1b]8;;bad"));
                assert!(!text.contains('\x07'));
                assert_eq!(text.lines().count(), 2);
                eyre::Ok(())
            })
            .unwrap();
    }
}
