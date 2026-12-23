use cloud_terrastodon_app::CliOutput;
use cloud_terrastodon_auth_cli::AzureAuthenticationArgs;
use cloud_terrastodon_azure::EntraApplicationObjectId;
use cloud_terrastodon_azure::EntraApplicationRegistration;
use cloud_terrastodon_azure::EntraApplicationRegistrationGetRequest;
use cloud_terrastodon_azure::EntraApplicationRegistrationListRequest;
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
use eyre::bail;
use facet::Facet;
use facet::Shape;
use std::sync::Arc;
use tracing::info;

/// Show a single Entra (Azure AD) application registration.
#[derive(Facet, Debug, Clone)]
pub struct AzureEntraApplicationRegistrationShowArgs {
    #[facet(flatten)]
    pub authentication: AzureAuthenticationArgs,

    /// Application registration object id, app id, display name, identifier URI, or unique name.
    #[facet(figue::positional)]
    pub application_registration: String,

    /// Fetch fresh application registration data.
    #[facet(figue::named, default)]
    pub no_cache: bool,
}

impl AzureEntraApplicationRegistrationShowArgs {
    pub async fn invoke(self, executor: &CloudTerrastodonExecutor) -> Result<CliOutput> {
        Ok(CliOutput::facet(self.execute(executor).await?))
    }
}

impl Operation for AzureEntraApplicationRegistrationShowArgs {
    type Subspace = SingleActionSubspace;
    type Output = Arc<EntraApplicationRegistration>;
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
                action_subspace_ref::<EntraApplicationRegistrationGetRequest>(
                    SingleActionSubspace::Default,
                ),
                action_subspace_ref::<EntraApplicationRegistrationListRequest>(
                    SingleActionSubspace::Default,
                ),
            ],
        )
    }

    fn invoke<'a>(self, executor: CloudTerrastodonExecutor) -> ExecutionFuture<'a, Self::Output>
    where
        Self: 'a,
    {
        Box::pin(async move {
            let authentication = self.authentication.resolve(&executor).await?;
            info!(needle = %self.application_registration, tenant_id = %authentication.tenant_id, "Fetching application registrations");
            let needle = self.application_registration.trim();

            if let Ok(application_object_id) = needle.parse::<EntraApplicationObjectId>() {
                match (EntraApplicationRegistrationGetRequest {
                    application_object_id,
                    authentication,
                })
                .execute(&executor)
                .with_invalidation(self.no_cache)
                .await
                {
                    Ok(application) => {
                        return Ok(application);
                    }
                    Err(error) => {
                        info!(
                            %error,
                            "Object-id lookup did not match; checking alternate application identifiers"
                        );
                    }
                }
            }

            let applications = EntraApplicationRegistrationListRequest { authentication }
                .execute(&executor)
                .with_invalidation(self.no_cache)
                .await?;
            info!(
                count = applications.len(),
                "Fetched application registrations"
            );

            let mut matches = applications
                .into_iter()
                .filter(|application| matches_application_registration(application, needle))
                .collect::<Vec<_>>();

            match matches.len() {
                0 => {
                    bail!("No application registration found matching '{}'.", needle);
                }
                1 => Ok(matches.remove(0)),
                _ => {
                    matches.sort_by_key(|application| application.id.to_string());
                    let ids = matches
                        .iter()
                        .map(|application| application.id.to_string())
                        .collect::<Vec<_>>()
                        .join("\n  ");
                    bail!(
                        "Multiple application registrations matched '{}'. Use a full object id.\n  {}",
                        needle,
                        ids
                    );
                }
            }
        })
    }
}

async fn prepare_entra_application_registration_show(
    args: &mut AzureEntraApplicationRegistrationShowArgs,
    executor: &CloudTerrastodonExecutor,
) -> Result<Option<ResolvedAuthenticationScope>> {
    args.authentication
        .pin_authentication_scope(executor)
        .await
        .wrap_err("resolving the standalone shell's Azure identity")
        .map(Some)
}

cloud_terrastodon_registry::register_thing!(AzureEntraApplicationRegistrationShowArgs);
cloud_terrastodon_registry::register_operation!(AzureEntraApplicationRegistrationShowArgs, cli);
cloud_terrastodon_app::register_cli_prepare!(
    AzureEntraApplicationRegistrationShowArgs,
    prepare_entra_application_registration_show
);

fn matches_application_registration(
    application: &EntraApplicationRegistration,
    needle: &str,
) -> bool {
    application.id.to_string() == needle
        || application.app_id.to_string() == needle
        || application.display_name.eq_ignore_ascii_case(needle)
        || application
            .unique_name
            .as_deref()
            .map(|value| value.eq_ignore_ascii_case(needle))
            .unwrap_or(false)
        || application
            .identifier_uris
            .iter()
            .any(|uri| uri.eq_ignore_ascii_case(needle))
}

#[cfg(test)]
mod tests {
    use super::matches_application_registration;
    use arbitrary::Arbitrary;
    use arbitrary::Unstructured;
    use cloud_terrastodon_azure::EntraApplicationRegistration;

    fn sample_application_registration() -> EntraApplicationRegistration {
        let data = (0u8..=255).cycle().take(4096).collect::<Vec<_>>();
        let mut unstructured = Unstructured::new(&data);
        EntraApplicationRegistration::arbitrary(&mut unstructured)
            .expect("sample application registration should be generated from arbitrary")
    }

    #[test]
    fn matches_by_identifier_uri() {
        let mut application = sample_application_registration();
        application.identifier_uris = vec!["api://contoso/example-app".to_string()];

        assert!(matches_application_registration(
            &application,
            "api://contoso/example-app"
        ));
    }

    #[test]
    fn matches_by_unique_name() {
        let mut application = sample_application_registration();
        application.unique_name = Some("contoso-my-app".to_string());

        assert!(matches_application_registration(
            &application,
            "contoso-my-app"
        ));
    }
}
