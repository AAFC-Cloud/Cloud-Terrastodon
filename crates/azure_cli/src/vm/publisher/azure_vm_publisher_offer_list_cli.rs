use cloud_terrastodon_app::CliOutput;
use cloud_terrastodon_auth_cli::AzureAuthenticationArgs;
use cloud_terrastodon_azure::AzureComputePublisherImageOfferListRequest;
use cloud_terrastodon_azure::AzureLocationName;
use cloud_terrastodon_azure::AzureSubscriptionListRequest;
use cloud_terrastodon_azure::ComputePublisherName;
use cloud_terrastodon_azure::ComputePublisherVmImageOfferId;
use cloud_terrastodon_command::CancellationScope;
use cloud_terrastodon_execution::CloudTerrastodonExecutor;
use cloud_terrastodon_execution::ExecutableRequest;
use cloud_terrastodon_execution::ExecutionFuture;
use cloud_terrastodon_execution::Operation;
use cloud_terrastodon_execution::Peek;
use cloud_terrastodon_execution::ResolvedAuthenticationScope;
use cloud_terrastodon_execution::action_subspace_ref;
use cloud_terrastodon_registry::ActionSubspaceSpec;
use cloud_terrastodon_registry::SingleActionSubspace;
use eyre::Result;
use eyre::WrapErr;
use facet::Facet;
use facet::Shape;
use std::io::Write;
use tracing::info;

/// List offers from a publisher for a subscription and location.
#[derive(Facet, Debug, Clone)]
pub struct AzureVmPublisherOfferListArgs {
    #[facet(flatten)]
    pub authentication: AzureAuthenticationArgs,

    /// Subscription id or name to query. If an id is provided it will be parsed, otherwise
    /// the list of subscriptions will be searched for a subscription with a matching name.
    /// This scope is explicit and independent of the selected account.
    #[facet(figue::named)]
    pub subscription: String,

    /// Location to query. Defaults to `canadacentral`.
    #[facet(figue::named)]
    pub location: Option<AzureLocationName>,

    /// Publisher name to query (e.g. center-for-internet-security-inc).
    #[facet(figue::named)]
    pub publisher: String,
}

impl Operation for AzureVmPublisherOfferListArgs {
    type Subspace = SingleActionSubspace;
    type Output = Vec<ComputePublisherVmImageOfferId>;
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
            &[],
            [
                action_subspace_ref::<AzureSubscriptionListRequest>(SingleActionSubspace::Default),
                action_subspace_ref::<AzureComputePublisherImageOfferListRequest>(SingleActionSubspace::Default),
            ],
        )
    }

    fn invoke<'a>(self, executor: CloudTerrastodonExecutor) -> ExecutionFuture<'a, Self::Output>
    where
        Self: 'a,
    {
        Box::pin(async move {
            let authentication = self.authentication.resolve(&executor).await?;
            // Resolve the subscription argument (string) into a SubscriptionId.
            let subscription = {
                let s = self.subscription;
                let s = s.trim();
                // First, try to parse as a subscription id (uuid or /subscriptions/<uuid>).
                match s.parse() {
                    Ok(id) => id,
                    Err(_) => {
                        // Try to match by subscription name (case-insensitive).
                        let subs = AzureSubscriptionListRequest { authentication }
                            .execute(&executor)
                            .await?;
                        let target = s.to_lowercase();
                        if let Some(found) = subs
                            .into_iter()
                            .find(|sub| sub.name.eq_ignore_ascii_case(&target))
                        {
                            found.id
                        } else {
                            eyre::bail!("No subscription found matching id or name '{s}'");
                        }
                    }
                }
            };

            let location = self.location.unwrap_or(AzureLocationName::CanadaCentral);

            let publisher = self.publisher.parse::<ComputePublisherName>()?;

            info!(subscription = %subscription, location = %location, publisher = %publisher, "Fetching VM publisher offers");
            AzureComputePublisherImageOfferListRequest {
                authentication,
                subscription_id: subscription,
                location,
                publisher_name: publisher,
            }
            .execute(&executor)
            .await
        })
    }
}

impl AzureVmPublisherOfferListArgs {
    pub async fn invoke(self, executor: &CloudTerrastodonExecutor) -> Result<CliOutput> {
        Ok(CliOutput::facet_with_text(
            self.execute(executor).await?,
            write_offers,
        ))
    }
}

fn write_offers(
    values: &Vec<ComputePublisherVmImageOfferId>,
    writer: &mut dyn Write,
    cancellation: &CancellationScope,
) -> Result<()> {
    for value in values {
        cancellation.bail_if_cancelled()?;
        writeln!(writer, "{value}")?;
    }
    Ok(())
}

async fn prepare_vm_publisher_offer_list(
    args: &mut AzureVmPublisherOfferListArgs,
    executor: &CloudTerrastodonExecutor,
) -> Result<Option<ResolvedAuthenticationScope>> {
    args.authentication
        .pin_authentication_scope(executor)
        .await
        .wrap_err("resolving the standalone shell's Azure identity")
        .map(Some)
}

cloud_terrastodon_registry::register_thing!(AzureVmPublisherOfferListArgs);
cloud_terrastodon_registry::register_operation!(
    AzureVmPublisherOfferListArgs,
    cli {
        ask_by_default: true,
    },
);
cloud_terrastodon_app::register_cli_prepare!(
    AzureVmPublisherOfferListArgs,
    prepare_vm_publisher_offer_list
);
cloud_terrastodon_app::register_cli_text_formatter!(
    AzureVmPublisherOfferListArgs,
    Vec<ComputePublisherVmImageOfferId>,
    write_offers
);
