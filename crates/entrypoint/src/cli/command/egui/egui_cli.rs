use super::egui_demo_mode_cli::EguiDemoModeArgs;
use crate::version::full_version;
use cloud_terrastodon_auth::CloudTerrastodonAccountStore;
use cloud_terrastodon_auth_cli::AzureAuthenticationArgs;
use cloud_terrastodon_auth_types::AuthSource;
use cloud_terrastodon_azure_devops::AzureDevOpsOrganizationUrl;
use cloud_terrastodon_cache::WorkCacheActivity;
use cloud_terrastodon_config::Config;
use cloud_terrastodon_config::EguiConfig;
use cloud_terrastodon_execution::CloudTerrastodonExecutor;
use cloud_terrastodon_ui_egui::egui_main;
use cloud_terrastodon_ui_egui::egui_main_with_shared_cache;
use eyre::Result;
use eyre::eyre;
use facet::Facet;
use teamy_tracing::capture::LogBuffer;

/// Launch the egui-based graphical interface.
#[derive(Facet, Debug, Clone, Default)]
pub struct EguiArgs {
    #[facet(flatten)]
    pub authentication: AzureAuthenticationArgs,
    /// Azure DevOps organization to browse alongside the selected Azure tenant.
    #[facet(figue::named, figue::alias = "org", default)]
    pub organization: Option<AzureDevOpsOrganizationUrl>,
    #[facet(figue::subcommand, default)]
    pub command: Option<EguiCommand>,
}

#[derive(Facet, Debug, Clone)]
#[repr(u8)]
pub enum EguiCommand {
    DemoMode(EguiDemoModeArgs),
}

impl EguiArgs {
    pub(crate) fn launches_window(&self) -> bool {
        self.command.is_none()
    }

    pub async fn invoke(
        self,
        executor: &CloudTerrastodonExecutor,
        log_capture: Option<LogBuffer>,
    ) -> Result<()> {
        if let Some(EguiCommand::DemoMode(args)) = self.command {
            return Box::pin(args.invoke(executor.cancellation())).await;
        }
        let log_capture =
            log_capture.ok_or_else(|| eyre!("egui requires application-owned log capture"))?;
        self.invoke_with_cache_activity(executor, log_capture, None)
            .await
    }

    pub(crate) async fn invoke_with_cache_activity(
        self,
        executor: &CloudTerrastodonExecutor,
        log_capture: LogBuffer,
        cache_activity: Option<WorkCacheActivity>,
    ) -> Result<()> {
        let account_store = CloudTerrastodonAccountStore::configured();
        let config = EguiConfig::load().await?;
        // A demo window selects its persisted account during initialization.
        let org = if config.demo_account.is_some() {
            None
        } else {
            self.organization
        };
        // Revalidate the remembered registration when the CLI leaves account selection to the window.
        let authentication = if config.demo_account.is_some()
            || self.authentication.auth_source == AuthSource::None
        {
            Ok(None)
        } else if self.authentication.account.is_none()
            && self.authentication.tenant.is_none()
            && self.authentication.auth_source == AuthSource::Auto
            && let Some(saved) = config.azure_authentication
            && let Ok(selection) = account_store.resolve_azure_selection(
                saved.tenant_id,
                Some(&saved.account_id.to_string()),
                saved.auth_source.into(),
            )
        {
            Ok(Some(selection))
        } else {
            self.authentication.resolve(executor).await.map(Some)
        };
        let app_info = full_version()?.to_string();
        match cache_activity {
            Some(activity) => {
                egui_main_with_shared_cache(
                    app_info,
                    org,
                    authentication,
                    account_store,
                    log_capture,
                    executor,
                    activity,
                )
                .await
            }
            None => {
                egui_main(
                    app_info,
                    org,
                    authentication,
                    account_store,
                    log_capture,
                    executor,
                )
                .await
            }
        }
    }
}
