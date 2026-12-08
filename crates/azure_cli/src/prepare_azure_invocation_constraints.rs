use cloud_terrastodon_auth_cli::AzureAuthenticationArgs;
use cloud_terrastodon_execution::CloudTerrastodonExecutor;
use cloud_terrastodon_registry::InvocationConstraints;
use eyre::Result;
use eyre::WrapErr;

/// Pin a bearer selection so the command executes under the same identity shown for approval.
pub(crate) async fn prepare_azure_invocation_constraints(
    arguments: &mut AzureAuthenticationArgs,
    executor: &CloudTerrastodonExecutor,
) -> Result<Option<InvocationConstraints>> {
    let authentication = arguments
        .resolve(executor)
        .await
        .wrap_err("resolving the standalone shell's Azure identity")?;
    *arguments = authentication.into();
    Ok(Some(InvocationConstraints::default().with(authentication)))
}
