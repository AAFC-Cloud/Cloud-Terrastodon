use crate::cost::AzureCostSubscriptionArgumentCli;
use cloud_terrastodon_app::CliOutput;
use cloud_terrastodon_auth_cli::AzureAuthenticationArgs;
use cloud_terrastodon_azure::AzureBillingInvoice;
use cloud_terrastodon_azure::AzureBillingInvoiceListRequest;
use cloud_terrastodon_azure::AzureBillingInvoiceScope;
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
use eyre::ensure;
use facet::Facet;
use facet::Shape;
use jiff::civil::Date;

/// List Azure Billing invoices for a billing account or subscription.
#[derive(Debug, Clone, Facet)]
pub struct AzureBillingInvoiceListArgs {
    #[facet(flatten)]
    pub authentication: AzureAuthenticationArgs,
    /// Billing account name/ID to query (mutually exclusive with `--subscription`).
    #[facet(figue::named)]
    pub billing_account: Option<String>,
    /// Subscription ID to query (mutually exclusive with `--billing-account`).
    #[facet(figue::named)]
    pub subscription: Option<AzureCostSubscriptionArgumentCli>,
    /// Inclusive billing period start date (`YYYY-MM-DD`).
    #[facet(figue::named)]
    pub period_start: Option<Date>,
    /// Inclusive billing period end date (`YYYY-MM-DD`).
    #[facet(figue::named)]
    pub period_end: Option<Date>,
    /// Refresh cached Billing invoice responses for the selected scope.
    #[facet(
        figue::named,
        figue::alias = "skip-cache",
        figue::alias = "clean",
        default = false
    )]
    pub no_cache: bool,
}

impl AzureBillingInvoiceListArgs {
    fn resolve_scope(&self) -> Result<AzureBillingInvoiceScope> {
        if let (Some(start), Some(end)) = (self.period_start, self.period_end) {
            ensure!(
                start <= end,
                "--period-start ({start}) must be on or before --period-end ({end})"
            );
        }
        match (&self.billing_account, self.subscription) {
            (Some(account), None) => {
                let trimmed = account.trim();
                ensure!(!trimmed.is_empty(), "--billing-account must not be empty");
                ensure!(
                    !trimmed.contains('/')
                        && !trimmed.contains('\\')
                        && trimmed != "."
                        && trimmed != "..",
                    "--billing-account must be a single billing account name"
                );
                Ok(AzureBillingInvoiceScope::BillingAccount(trimmed.to_owned()))
            }
            (None, Some(subscription_id)) => Ok(AzureBillingInvoiceScope::Subscription(
                subscription_id.into_subscription_id(),
            )),
            (Some(_), Some(_)) => {
                eyre::bail!("specify either --billing-account or --subscription, not both");
            }
            (None, None) => {
                eyre::bail!("specify either --billing-account <name> or --subscription <id>");
            }
        }
    }

    pub async fn invoke(self, executor: &CloudTerrastodonExecutor) -> Result<CliOutput> {
        Ok(CliOutput::facet(self.execute(executor).await?))
    }
}

impl Operation for AzureBillingInvoiceListArgs {
    type Subspace = SingleActionSubspace;
    type Output = Vec<AzureBillingInvoice>;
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
            [action_subspace_ref::<AzureBillingInvoiceListRequest>(
                SingleActionSubspace::Default,
            )],
        )
    }

    fn validate(&self) -> Result<()> {
        self.resolve_scope()?;
        Ok(())
    }

    fn invoke<'a>(self, executor: CloudTerrastodonExecutor) -> ExecutionFuture<'a, Self::Output>
    where
        Self: 'a,
    {
        Box::pin(async move {
            let scope = self.resolve_scope()?;
            let authentication = self.authentication.resolve(&executor).await?;
            AzureBillingInvoiceListRequest {
                authentication,
                scope,
                period_start_date: self.period_start,
                period_end_date: self.period_end,
            }
            .execute(&executor)
            .with_invalidation(self.no_cache)
            .await
        })
    }
}

async fn prepare_billing_invoice_list(
    args: &mut AzureBillingInvoiceListArgs,
    executor: &CloudTerrastodonExecutor,
) -> Result<Option<ResolvedAuthenticationScope>> {
    args.authentication
        .pin_authentication_scope(executor)
        .await
        .wrap_err("resolving the standalone shell's Azure identity")
        .map(Some)
}

cloud_terrastodon_registry::register_thing!(AzureBillingInvoiceListArgs);
cloud_terrastodon_registry::register_operation!(AzureBillingInvoiceListArgs, cli);
cloud_terrastodon_app::register_cli_prepare!(
    AzureBillingInvoiceListArgs,
    prepare_billing_invoice_list
);

#[cfg(test)]
mod tests {
    use super::*;
    use facet::Facet;

    #[derive(Debug, Facet)]
    struct ParseArgs {
        #[facet(flatten)]
        args: AzureBillingInvoiceListArgs,
    }

    fn parse(arguments: &[&str]) -> Result<AzureBillingInvoiceListArgs> {
        let config = figue::builder::<ParseArgs>()
            .map_err(|error| eyre::eyre!("{error}"))?
            .cli(|cli| {
                cli.args_os(arguments.iter().map(std::ffi::OsString::from))
                    .strict()
            })
            .build();
        figue::Driver::new(config)
            .run()
            .into_result()
            .map(|out| out.value.args)
            .map_err(|error| eyre::eyre!("{error}"))
    }

    #[test]
    fn requires_exactly_one_invoice_scope_and_valid_period() -> Result<()> {
        assert!(parse(&[])?.validate().is_err());
        assert!(
            parse(&[
                "--billing-account",
                "acct-1",
                "--subscription",
                "00000000-0000-0000-0000-000000000001",
            ])?
            .validate()
            .is_err()
        );
        assert!(
            parse(&[
                "--billing-account",
                "acct-1",
                "--period-start",
                "2026-06-01",
                "--period-end",
                "2026-05-01",
            ])?
            .validate()
            .is_err()
        );

        let valid = parse(&[
            "--billing-account",
            "acct-1",
            "--period-start",
            "2026-01-01",
            "--period-end",
            "2026-06-30",
        ])?;
        valid.validate()?;
        assert_eq!(
            valid.resolve_scope()?,
            AzureBillingInvoiceScope::BillingAccount("acct-1".to_owned())
        );
        Ok(())
    }
}
