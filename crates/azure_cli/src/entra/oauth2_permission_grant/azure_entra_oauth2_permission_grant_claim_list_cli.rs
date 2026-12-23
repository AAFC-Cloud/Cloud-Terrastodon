use super::azure_entra_oauth2_permission_grant_claim_list_output::AzureEntraOAuth2PermissionGrantClaimListOutput;
use cloud_terrastodon_app::CliOutput;
use cloud_terrastodon_auth_cli::AzureAuthenticationArgs;
use cloud_terrastodon_auth_types::AzureBearerAuthenticationSelection;
use cloud_terrastodon_azure::EntraOAuth2PermissionScopeListRequest;
use cloud_terrastodon_azure::EntraServicePrincipal;
use cloud_terrastodon_azure::EntraServicePrincipalListRequest;
use cloud_terrastodon_azure::EntraServicePrincipalObjectId;
use cloud_terrastodon_azure::EntraServicePrincipalRequest;
use cloud_terrastodon_azure::OAuth2PermissionScope;
use cloud_terrastodon_azure::OAuth2PermissionScopeKind;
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

/// List the delegated OAuth2 permission claims exposed by a service principal.
#[derive(Facet, Debug, Clone)]
pub struct AzureEntraOAuth2PermissionGrantClaimListArgs {
    #[facet(flatten)]
    pub authentication: AzureAuthenticationArgs,

    /// Resource service principal object id, app id, display name, or service principal name.
    #[facet(figue::positional)]
    pub service_principal: String,
}

impl Operation for AzureEntraOAuth2PermissionGrantClaimListArgs {
    type Subspace = SingleActionSubspace;
    type Output = Vec<OAuth2PermissionScope>;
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
                action_subspace_ref::<EntraServicePrincipalRequest>(SingleActionSubspace::Default),
                action_subspace_ref::<EntraServicePrincipalListRequest>(
                    SingleActionSubspace::Default,
                ),
                action_subspace_ref::<EntraOAuth2PermissionScopeListRequest>(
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
            let service_principal_id = resolve_service_principal_id(
                authentication,
                self.service_principal.trim(),
                &executor,
            )
            .await?;

            info!(
                tenant_id = %authentication.tenant_id,
                %service_principal_id,
                "Fetching delegated OAuth2 permission claims"
            );
            let scopes = EntraOAuth2PermissionScopeListRequest {
                service_principal_id: (service_principal_id),
                authentication,
            }
            .execute(&executor)
            .await?;
            let mut scopes = scopes
                .iter()
                .map(clone_oauth2_permission_scope)
                .collect::<Vec<_>>();
            scopes.sort_by(|left, right| left.value.cmp(&right.value));
            Ok(scopes)
        })
    }
}

impl AzureEntraOAuth2PermissionGrantClaimListArgs {
    pub async fn invoke(self, executor: &CloudTerrastodonExecutor) -> Result<CliOutput> {
        let scopes = Arc::new(self.execute(executor).await?);
        Ok(CliOutput::new(
            AzureEntraOAuth2PermissionGrantClaimListOutput { scopes },
        ))
    }
}

fn clone_oauth2_permission_scope(scope: &OAuth2PermissionScope) -> OAuth2PermissionScope {
    OAuth2PermissionScope {
        admin_consent_description: scope.admin_consent_description.clone(),
        admin_consent_display_name: scope.admin_consent_display_name.clone(),
        id: scope.id,
        is_enabled: scope.is_enabled,
        kind: scope.kind.as_ref().map(|kind| match kind {
            OAuth2PermissionScopeKind::Admin => OAuth2PermissionScopeKind::Admin,
            OAuth2PermissionScopeKind::User => OAuth2PermissionScopeKind::User,
        }),
        origin: scope.origin.clone(),
        user_consent_description: scope.user_consent_description.clone(),
        user_consent_display_name: scope.user_consent_display_name.clone(),
        value: scope.value.clone(),
    }
}

async fn prepare_entra_oauth2_permission_grant_claim_list(
    args: &mut AzureEntraOAuth2PermissionGrantClaimListArgs,
    executor: &CloudTerrastodonExecutor,
) -> Result<Option<ResolvedAuthenticationScope>> {
    args.authentication
        .pin_authentication_scope(executor)
        .await
        .wrap_err("resolving the standalone shell's Azure identity")
        .map(Some)
}

cloud_terrastodon_registry::register_thing!(AzureEntraOAuth2PermissionGrantClaimListArgs);
cloud_terrastodon_registry::register_operation!(AzureEntraOAuth2PermissionGrantClaimListArgs, cli);
cloud_terrastodon_app::register_cli_prepare!(
    AzureEntraOAuth2PermissionGrantClaimListArgs,
    prepare_entra_oauth2_permission_grant_claim_list
);

async fn resolve_service_principal_id(
    authentication: AzureBearerAuthenticationSelection,
    needle: &str,
    executor: &CloudTerrastodonExecutor,
) -> Result<EntraServicePrincipalObjectId> {
    if let Ok(service_principal_id) = needle.parse::<EntraServicePrincipalObjectId>() {
        match (EntraServicePrincipalRequest {
            service_principal_id: (service_principal_id),
            authentication,
        })
        .execute(executor)
        .await
        {
            Ok(_) => return Ok(service_principal_id),
            Err(error) => {
                info!(
                    %error,
                    "Object-id lookup did not match; checking alternate service-principal identifiers"
                );
            }
        }
    }

    let service_principals = EntraServicePrincipalListRequest { authentication }
        .execute(executor)
        .await?;
    let mut matches = service_principals
        .iter()
        .filter(|service_principal| matches_service_principal(service_principal, needle))
        .collect::<Vec<_>>();

    match matches.len() {
        0 => {
            bail!("No service principal found matching '{}'.", needle);
        }
        1 => Ok(matches.remove(0).id),
        _ => {
            matches.sort_by_key(|service_principal| service_principal.id.to_string());
            let ids = matches
                .iter()
                .map(|service_principal| service_principal.id.to_string())
                .collect::<Vec<_>>()
                .join("\n  ");
            bail!(
                "Multiple service principals matched '{}'. Use a full object id.\n  {}",
                needle,
                ids
            );
        }
    }
}

fn matches_service_principal(service_principal: &EntraServicePrincipal, needle: &str) -> bool {
    service_principal.id.to_string() == needle
        || service_principal.app_id.to_string() == needle
        || service_principal.display_name.eq_ignore_ascii_case(needle)
        || service_principal
            .app_display_name
            .as_deref()
            .map(|value| value.eq_ignore_ascii_case(needle))
            .unwrap_or(false)
        || service_principal
            .service_principal_names
            .iter()
            .any(|name| name.eq_ignore_ascii_case(needle))
}

#[cfg(test)]
mod tests {
    use super::matches_service_principal;
    use cloud_terrastodon_azure::EntraServicePrincipal;

    fn sample_service_principal() -> EntraServicePrincipal {
        EntraServicePrincipal {
            account_enabled: true,
            add_ins: Vec::new(),
            alternative_names: Vec::new(),
            app_description: None,
            app_display_name: None,
            app_id: "22222222-2222-2222-2222-222222222222"
                .parse()
                .expect("fixture app id should parse"),
            app_owner_organization_id: None,
            app_role_assignment_required: false,
            app_roles: Vec::new(),
            application_template_id: None,
            created_date_time: jiff::Timestamp::new(1_700_000_000, 0)
                .expect("fixture timestamp should be valid"),
            deleted_date_time: None,
            description: None,
            disabled_by_microsoft_status: None,
            display_name: "Contoso Test Service".to_string(),
            homepage: None,
            id: "33333333-3333-3333-3333-333333333333"
                .parse()
                .expect("fixture object id should parse"),
            info: None,
            key_credentials: Vec::new(),
            login_url: None,
            logout_url: None,
            notes: None,
            notification_email_addresses: Vec::new(),
            oauth2_permission_scopes: Vec::new(),
            password_credentials: Vec::new(),
            preferred_single_sign_on_mode: None,
            preferred_token_signing_key_thumbprint: None,
            reply_urls: Vec::new(),
            resource_specific_application_permissions: Vec::new(),
            saml_single_sign_on_settings: None,
            service_principal_names: Vec::new(),
            service_principal_type: "Application".to_string(),
            sign_in_audience: None,
            tags: Vec::new(),
            token_encryption_key_id: None,
            verified_publisher: None,
        }
    }

    #[test]
    fn matches_by_app_id() {
        let mut service_principal = sample_service_principal();
        assert!(!matches_service_principal(
            &service_principal,
            "11111111-1111-1111-1111-111111111111"
        ));
        service_principal.app_id = "11111111-1111-1111-1111-111111111111"
            .parse()
            .expect("test app id should parse");

        assert!(matches_service_principal(
            &service_principal,
            "11111111-1111-1111-1111-111111111111"
        ));
    }

    #[test]
    fn matches_by_display_name_case_insensitively() {
        let mut service_principal = sample_service_principal();
        assert!(!matches_service_principal(
            &service_principal,
            "microsoft graph"
        ));
        service_principal.display_name = "Microsoft Graph".to_string();

        assert!(matches_service_principal(
            &service_principal,
            "microsoft graph"
        ));
    }
}
