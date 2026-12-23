use crate::app::MyApp;
use crate::gui_work_cache::GuiWorkCache;
use crate::portal_typography;
#[cfg(windows)]
use crate::windows_focus_sync::WindowsFocusSync;
use cloud_terrastodon_auth::CloudTerrastodonAccountStore;
use cloud_terrastodon_auth_types::AzureBearerAuthenticationSelection;
use cloud_terrastodon_azure_devops::AzureDevOpsOrganizationUrl;
use cloud_terrastodon_command::app_work::AppWorkTracker;
use cloud_terrastodon_config::Config;
use cloud_terrastodon_execution::CloudTerrastodonExecutor;
use cloud_terrastodon_pathing::AppDir;
use eframe::NativeOptions;
#[cfg(windows)]
use eframe::egui::IconData;
use eframe::egui::ViewportBuilder;
use eframe::egui::ViewportCommand;
use eframe::egui::ViewportId;
use eframe::egui::Visuals;
use eyre::WrapErr;
use eyre::eyre;
use std::future::Future;
use std::panic::AssertUnwindSafe;
use std::panic::catch_unwind;
use std::panic::resume_unwind;
use std::pin::Pin;
use std::sync::mpsc::sync_channel;
use teamy_tracing::DiagnosticReport;
use teamy_tracing::capture::LogBuffer;
use tokio::runtime;
use tokio::task::block_in_place;
use tracing::info;

pub async fn run_app(
    app_info: String,
    azure_devops_organization: Option<AzureDevOpsOrganizationUrl>,
    authentication: eyre::Result<Option<AzureBearerAuthenticationSelection>>,
    account_store: CloudTerrastodonAccountStore,
    log_capture: LogBuffer,
    executor: &CloudTerrastodonExecutor,
) -> eyre::Result<()> {
    run_app_with_work_cache_boxed(
        app_info,
        azure_devops_organization,
        authentication,
        account_store,
        log_capture,
        executor,
        GuiWorkCache::CallerOwned,
    )
    .await
}

/// Erase the concrete GUI future type at the crate boundary so downstream crates
/// (notably `cloud_terrastodon_entrypoint`) do not monomorphize `MyApp` drop glue
/// or `CancellableScopeFuture` state machines into their shared codegen unit.
#[inline(never)]
pub(crate) fn run_app_with_work_cache_boxed<'a>(
    app_info: String,
    azure_devops_organization: Option<AzureDevOpsOrganizationUrl>,
    authentication: eyre::Result<Option<AzureBearerAuthenticationSelection>>,
    account_store: CloudTerrastodonAccountStore,
    log_capture: LogBuffer,
    executor: &'a CloudTerrastodonExecutor,
    work_cache: GuiWorkCache,
) -> Pin<Box<dyn Future<Output = eyre::Result<()>> + 'a>> {
    Box::pin(run_app_with_work_cache(
        app_info,
        azure_devops_organization,
        authentication,
        account_store,
        log_capture,
        executor,
        work_cache,
    ))
}

/// Default opening inner window size in logical points.
pub(crate) const DEFAULT_WINDOW_INNER_SIZE: [f32; 2] = [1280.0, 800.0];
/// Minimum inner window size in logical points across all monitor DPIs.
pub(crate) const MIN_WINDOW_INNER_SIZE: [f32; 2] = [320.0, 240.0];

/// Strip legacy window geometry loaded from `eframe`'s persisted `.ron` file.
///
/// `eframe 0.36.2` still loads any persisted `"window"` entry even when `persist_window`
/// is `false`, and `egui-winit` passes that position as `LogicalPosition` which `winit 0.30.13`
/// scales by the primary monitor's DPI (pushing secondary-monitor windows offscreen in mixed-DPI
/// setups). Clearing those fields lets Win32 create the hidden window cleanly before
/// [`crate::window_placement::WindowPlacement`] restores exact physical-pixel coordinates.
fn clear_eframe_persisted_window_geometry(mut builder: ViewportBuilder) -> ViewportBuilder {
    builder.position = None;
    builder.inner_size = Some(DEFAULT_WINDOW_INNER_SIZE.into());
    builder.maximized = None;
    builder.fullscreen = None;
    builder
}

pub(crate) async fn run_app_with_work_cache(
    app_info: String,
    azure_devops_organization: Option<AzureDevOpsOrganizationUrl>,
    authentication: eyre::Result<Option<AzureBearerAuthenticationSelection>>,
    account_store: CloudTerrastodonAccountStore,
    log_capture: LogBuffer,
    executor: &CloudTerrastodonExecutor,
    work_cache: GuiWorkCache,
) -> eyre::Result<()> {
    let (_shutdown, run) = executor.with_async_child_scope(move |executor| async move {
        let viewport = ViewportBuilder::default()
            .with_inner_size(DEFAULT_WINDOW_INNER_SIZE)
            .with_min_inner_size(MIN_WINDOW_INNER_SIZE);
        // Eframe installs its default icon again on the first frame unless an
        // explicit icon is supplied. Windows uses the executable resource below.
        #[cfg(windows)]
        let viewport = viewport.with_icon(IconData::default());
        let native_options = NativeOptions {
            viewport,
            persist_window: false,
            persistence_path: Some(AppDir::Config.join("egui_window_state.ron")),
            window_builder: Some(Box::new(clear_eframe_persisted_window_geometry)),
            run_and_return: true,
            ..Default::default()
        };

        let work_tracker = AppWorkTracker::new();
        let (shutdown_settings, settings_receiver) = sync_channel(1);

        {
            let work_tracker2 = work_tracker.clone();
            let app_executor = executor.clone();
            let result = catch_unwind(AssertUnwindSafe(|| {
                block_in_place(move || {
                    // Keep the wakeup registered until the native event loop
                    // exits, including while no UI frame is otherwise due.
                    let mut _shutdown_listener = None;
                    eframe::run_native(
                        "Cloud Terrastodon",
                        native_options,
                        Box::new(|cc: &eframe::CreationContext<'_>| {
                            #[cfg(windows)]
                            if let Err(error) = crate::bundled_window_icon::apply(cc) {
                                // Other SDK hosts may own different executable resources.
                                let report = DiagnosticReport::new(error);
                                tracing::debug!(
                                    error = report.as_error(),
                                    "No bundled window icon is available"
                                );
                            }
                            let gui = cc.egui_ctx.clone();
                            _shutdown_listener =
                                Some(app_executor.cancellation().register_listener(move |_| {
                                    // Sending a viewport command also requests its
                                    // repaint, waking an idle eframe event loop.
                                    gui.send_viewport_cmd_to(
                                        ViewportId::ROOT,
                                        ViewportCommand::Close,
                                    );
                                }));
                            // This gives us image support:
                            egui_extras::install_image_loaders(&cc.egui_ctx);
                            portal_typography::install(&cc.egui_ctx);
                            cc.egui_ctx.set_visuals(Visuals::light());
                            let mut app = runtime::Handle::current().block_on(async move {
                                MyApp::new(
                                    azure_devops_organization,
                                    authentication,
                                    account_store,
                                    log_capture,
                                    work_tracker2,
                                    shutdown_settings,
                                    app_info,
                                    &app_executor,
                                )
                                .await
                            })?;
                            app.work_cache = work_cache;
                            #[cfg(windows)]
                            {
                                app.windows_focus_sync =
                                    WindowsFocusSync::from_creation_context(cc);
                            }
                            app.initialize_window_placement(cc);
                            app.restore_portal_history(cc.storage);
                            app.record_portal_visit();
                            Ok(Box::new(app))
                        }),
                    )
                })
            }));
            executor.cancellation().request_cancel("GUI window closed");
            let drained = work_tracker.finish(executor.cancellation()).await;
            // A queued periodic save can be cancelled before it starts. The
            // native app transfers its final settings on exit, and these writes
            // run after earlier jobs so an older snapshot cannot overwrite them.
            let saved = executor
                .cancellation()
                .finish_required("save final GUI settings", async |_cleanup| {
                    if let Ok((egui_config, work_dirs_config)) = settings_receiver.try_recv() {
                        // Attempt both saves even if one fails.
                        let egui_saved = egui_config
                            .save()
                            .await
                            .wrap_err("Failed to save final GUI settings");
                        let work_dirs_saved = work_dirs_config
                            .save()
                            .await
                            .wrap_err("Failed to save final work-directory settings");
                        // The returned error owns primary-error presentation.
                        // Log only another failure that would otherwise be lost.
                        match (egui_saved, work_dirs_saved) {
                            (Err(primary), Err(secondary)) => {
                                let report = DiagnosticReport::new(secondary);
                                tracing::error!(
                                    error = report.as_error(),
                                    "Work-directory settings also failed to save"
                                );
                                return Err(primary);
                            }
                            (Err(error), Ok(())) | (Ok(()), Err(error)) => return Err(error),
                            (Ok(()), Ok(())) => {}
                        }
                    }
                    eyre::Ok(())
                })
                .await;
            let drained = match (drained, saved) {
                (Err(primary), Err(secondary)) => {
                    let report = DiagnosticReport::new(secondary);
                    tracing::error!(
                        error = report.as_error(),
                        "Settings also failed to save while background work failed"
                    );
                    Err(primary)
                }
                (Err(error), Ok(())) | (Ok(()), Err(error)) => Err(error),
                (Ok(()), Ok(())) => Ok(()),
            };
            match (result, drained) {
                (Err(panic), drain) => {
                    if let Err(drain_error) = drain {
                        let report = DiagnosticReport::new(drain_error);
                        tracing::error!(
                            error = report.as_error(),
                            "Background work failed while draining after a GUI panic"
                        );
                    }
                    resume_unwind(panic);
                }
                (Ok(Err(error)), drain) => {
                    if let Err(drain_error) = drain {
                        let report = DiagnosticReport::new(drain_error);
                        tracing::error!(
                            error = report.as_error(),
                            "Background work also failed during GUI shutdown"
                        );
                    }
                    // eframe can contain a non-Send glutin error, so its
                    // diagnostic must cross eyre's Send + Sync boundary as text.
                    return Err(eyre!("Failed to run app: {error:#?}"));
                }
                (Ok(Ok(())), drain) => drain?,
            }
        }

        info!("Goodbye!");

        Ok(())
    });
    // This sibling lease retains the GUI owner through shutdown without making
    // independently created SDK jobs inherit a blanket cancellation deferral.
    executor
        .cancellation()
        .deferred(
            "close GUI and drain background work",
            async move |_lifetime| run.await,
        )
        .await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clear_eframe_persisted_window_geometry_strips_stale_position_and_state() {
        let polluted = ViewportBuilder::default()
            .with_title("Cloud Terrastodon")
            .with_min_inner_size(MIN_WINDOW_INNER_SIZE)
            .with_position([7986.0, 1676.0])
            .with_inner_size([878.0, 1048.0])
            .with_maximized(true)
            .with_fullscreen(true);

        let cleaned = clear_eframe_persisted_window_geometry(polluted);
        assert_eq!(cleaned.position, None);
        assert_eq!(cleaned.inner_size, Some(DEFAULT_WINDOW_INNER_SIZE.into()));
        assert_eq!(cleaned.maximized, None);
        assert_eq!(cleaned.fullscreen, None);
        assert_eq!(cleaned.title.as_deref(), Some("Cloud Terrastodon"));
        assert_eq!(cleaned.min_inner_size, Some(MIN_WINDOW_INNER_SIZE.into()));
    }
}
