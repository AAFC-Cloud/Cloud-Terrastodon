use crate::agent_chat::AgentChat;
use crate::agent_chat::AgentChatAttachment;
use crate::autosave_info::AutoSaveBehaviour;
use crate::azure_account_manager::AzureAccountManager;
use crate::azure_account_operation::AzureAccountOperation;
use crate::azure_account_picker::AzureAccountPicker;
use crate::azure_account_profiles::AzureAccountProfiles;
use crate::azure_devops_organization_picker::AzureDevOpsOrganizationPicker;
use crate::azure_tenant_manager::AzureTenantManager;
use crate::canvas::CanvasAddress;
use crate::canvas::CanvasLibrary;
use crate::capture_gui_failure::capture_gui_failure;
use crate::cross_window_tab_drag::CrossWindowTabDrag;
use crate::favorites_preferences::FavoritesPreferences;
#[cfg(windows)]
use crate::file_drag_and_drop::track_file_drop_position;
use crate::gui_work_cache::GuiWorkCache;
use crate::local_path_preview::LocalPathPreview;
use crate::notebook_registry::NotebookRegistry;
use crate::portal_address::PortalAddress;
use crate::portal_azure_content::PortalAzureContent;
use crate::portal_background_work::PortalBackgroundWorkLogs;
use crate::portal_demo_workspace::PortalDemoWorkspace;
use crate::portal_favorites::PortalFavorites;
use crate::portal_helix_content::PortalHelixContent;
use crate::portal_history::PortalHistory;
use crate::portal_log_toast::PortalLogToast;
use crate::portal_page::PortalPage;
use crate::portal_pane_id::PortalPaneId;
use crate::portal_split_side::PortalSplitSide;
use crate::portal_tab_id::PortalTabId;
use crate::portal_tab_target::PortalTabTarget;
use crate::portal_tabs::PortalTabs;
use crate::portal_tabs::PortalTabsCloudExt;
use crate::portal_work_item_leave::PortalWorkItemLeave;
use crate::sidebar_state::SidebarState;
use crate::win32_window::MIN_WINDOW_INNER_SIZE;
use crate::window_control::WindowControl;
use crate::window_placement::WindowPlacement;
use crate::window_placement_tracker::WindowPlacementTracker;
#[cfg(windows)]
use crate::windows_focus_sync::WindowsFocusSync;
use cloud_terrastodon_auth::CloudTerrastodonAccountCatalogue;
use cloud_terrastodon_pathing::AppDir;
use std::collections::BTreeMap;
type DemoInventory = (
    Option<CloudTerrastodonAccountId>,
    CloudTerrastodonAccountCatalogue,
);
use cloud_terrastodon_auth::CloudTerrastodonAccountStore;
use cloud_terrastodon_auth::CredentialAuthenticationProvider;
use cloud_terrastodon_auth_types::AuthSource;
use cloud_terrastodon_auth_types::AzureBearerAuthenticationSelection;
use cloud_terrastodon_auth_types::CloudTerrastodonAccountId;
use cloud_terrastodon_auth_types::CloudTerrastodonAccountScope;
use cloud_terrastodon_azure_devops::AzureDevOpsOrganizationUrl;
use cloud_terrastodon_command::app_work::ActiveAppWork;
use cloud_terrastodon_command::app_work::AppWorkTracker;
use cloud_terrastodon_command::app_work::AppboundWorkFinishedMessage;
use cloud_terrastodon_command::app_work::Loadable;
use cloud_terrastodon_config::Config;
use cloud_terrastodon_config::EguiConfig;
use cloud_terrastodon_config::WorkDirsConfig;
use cloud_terrastodon_execution::CloudTerrastodonExecutor;
use eframe::App;
use eframe::CreationContext;
use eframe::Storage;
use eframe::egui::Context;
use eframe::egui::Id;
use eframe::egui::Pos2;
use eframe::egui::RawInput;
use eframe::egui::Ui;
use eframe::egui::Vec2;
use eyre::WrapErr;
use eyre::ensure;
use std::collections::HashMap;
use std::collections::HashSet;
use std::fmt::Debug;
use std::hash::Hash;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::mpsc::SyncSender;
use std::time::Duration;
use std::time::Instant;
use teamy_tracing::DiagnosticReport;
use teamy_tracing::capture::LogBuffer;
use teamy_tracing::gui::LogView;
use tokio::sync::mpsc::UnboundedReceiver;
use tokio::sync::mpsc::UnboundedSender;
use tracing::error;
use tracing::info;

pub struct MyApp {
    /// In standalone mode, this executor supplies the provider and scope while
    /// cache jobs bind their own active owner through `work_cache`.
    pub executor: CloudTerrastodonExecutor,
    pub(crate) work_cache: GuiWorkCache,
    pub(crate) azure_devops_organization_picker: AzureDevOpsOrganizationPicker,
    pub(crate) azure_devops_license_updates: HashSet<AzureDevOpsOrganizationUrl>,
    pub(crate) azure: PortalAzureContent,
    pub(crate) helix: PortalHelixContent,
    pub(crate) agent_chat: AgentChat,
    pub(crate) window_control: crate::window_control::WindowControl,
    pub(crate) window_events: crate::window_event_log::WindowEventLog,
    pub(crate) notebooks: NotebookRegistry,
    pub(crate) canvases: CanvasLibrary,
    pub(crate) background_window: bool,
    pub(crate) canvas_command: Option<fn(CanvasAddress) -> eyre::Result<String>>,
    pub(crate) nav_worker: crate::nav_snapshot_worker::NavSnapshotWorker,
    pub(crate) mods: crate::mod_manager::ModManager,
    mods_landing_checked: bool,
    pub(crate) operation_pages: HashMap<PortalTabId, crate::operation_page::OperationPage>,
    // The displayed content is attached while invoking its existing page widgets.
    azure_tab: PortalTabId,
    azure_tabs: HashMap<PortalTabId, PortalAzureContent>,
    next_account_generation: u64,
    pub account_picker: AzureAccountPicker,
    pub(crate) account_profiles: AzureAccountProfiles,
    pub(crate) demo_inventory: Option<std::sync::mpsc::Receiver<eyre::Result<DemoInventory>>>,
    pub(crate) account_store: CloudTerrastodonAccountStore,
    pub(crate) account_authentication: Arc<CredentialAuthenticationProvider>,
    /// Publishes each replacement authentication provider installed after account
    /// operations so long-lived background tasks (such as active Agent Chat turns)
    /// do not keep admitting work against a permanently closed provider.
    pub(crate) account_authentication_updates:
        tokio::sync::watch::Sender<Arc<CredentialAuthenticationProvider>>,
    pub(crate) account_manager: AzureAccountManager,
    pub(crate) account_operation: Option<AzureAccountOperation>,
    pub(crate) account_sign_in_failure: Option<DiagnosticReport>,
    pub(crate) tenant_manager: AzureTenantManager,
    /// Shared bounded history owned by the application, not a second GUI collector.
    pub log_capture: LogBuffer,
    pub log_view: LogView,
    pub(crate) background_work_logs: Option<PortalBackgroundWorkLogs>,
    pub(crate) log_toast_cursor: usize,
    pub(crate) log_toasts: Vec<PortalLogToast>,
    pub(crate) active_work_snapshot: Vec<ActiveAppWork>,
    pub(crate) activity_now: Instant,
    pub(crate) pending_log_jumps: HashMap<PortalTabId, usize>,
    pub(crate) tabs: PortalTabs,
    pub(crate) cross_window_drag: Option<CrossWindowTabDrag>,
    pub(crate) portal_addresses: HashMap<PortalTabId, PortalAddress>,
    pub(crate) work_item_leave: Option<PortalWorkItemLeave>,
    pub(crate) favorites: PortalFavorites,
    pub(crate) favorites_preferences: BTreeMap<String, FavoritesPreferences>,
    pub(crate) portal_history: PortalHistory,
    demo_workspace: Option<Box<PortalDemoWorkspace>>,
    pub(crate) demo_workspace_epoch: u64,
    pub(crate) navigation: SidebarState,
    pub(crate) local_path_previews: HashMap<PathBuf, Loadable<LocalPathPreview>>,
    pub tx: UnboundedSender<AppboundWorkFinishedMessage<MyApp>>,
    pub rx: UnboundedReceiver<AppboundWorkFinishedMessage<MyApp>>,
    pub egui_config: EguiConfig,
    pub egui_config_auto_save: AutoSaveBehaviour<EguiConfig>,
    pub work_dirs_config: WorkDirsConfig,
    pub work_dirs_config_auto_save: AutoSaveBehaviour<WorkDirsConfig>,
    pub work_tracker: AppWorkTracker,
    /// Transfers final settings to the owner for saving after earlier jobs drain.
    pub shutdown_settings: SyncSender<(EguiConfig, WorkDirsConfig)>,
    /// Formatted application version and revision for the About page.
    pub app_info: String,
    #[cfg(windows)]
    pub(crate) windows_focus_sync: WindowsFocusSync,
    pub(crate) window_placement: WindowPlacementTracker,
}

impl MyApp {
    #[allow(
        clippy::too_many_arguments,
        reason = "explicit GUI startup dependencies"
    )]
    pub async fn new(
        azure_devops_organization: Option<AzureDevOpsOrganizationUrl>,
        authentication: eyre::Result<Option<AzureBearerAuthenticationSelection>>,
        account_store: CloudTerrastodonAccountStore,
        log_capture: LogBuffer,
        work_tracker: AppWorkTracker,
        shutdown_settings: SyncSender<(EguiConfig, WorkDirsConfig)>,
        app_info: String,
        executor: &CloudTerrastodonExecutor,
    ) -> eyre::Result<Self> {
        Self::from_settings(
            azure_devops_organization,
            authentication,
            account_store,
            log_capture,
            work_tracker,
            shutdown_settings,
            app_info,
            executor,
            EguiConfig::load().await?,
            WorkDirsConfig::load().await?,
            WindowControl::start(),
        )
    }

    /// Construct a workspace with its own configuration and control channel.
    /// Settings I/O and connecting a live window are owned by the caller.
    #[allow(
        clippy::too_many_arguments,
        reason = "explicit GUI startup dependencies"
    )]
    fn from_settings(
        azure_devops_organization: Option<AzureDevOpsOrganizationUrl>,
        authentication: eyre::Result<Option<AzureBearerAuthenticationSelection>>,
        account_store: CloudTerrastodonAccountStore,
        log_capture: LogBuffer,
        work_tracker: AppWorkTracker,
        shutdown_settings: SyncSender<(EguiConfig, WorkDirsConfig)>,
        app_info: String,
        executor: &CloudTerrastodonExecutor,
        egui_config: EguiConfig,
        work_dirs_config: WorkDirsConfig,
        window_control: WindowControl,
    ) -> eyre::Result<Self> {
        let (tx, rx) = tokio::sync::mpsc::unbounded_channel::<AppboundWorkFinishedMessage<MyApp>>();
        let demo_account = egui_config.demo_account;
        let mut account_picker = AzureAccountPicker::new(&account_store, demo_account);
        let authentication = match (demo_account, authentication) {
            // Keep the regular selection parked as metadata while demo mode
            // installs its own account. The regular catalogue revalidates it on return.
            (Some(_), _) => egui_config.azure_authentication,
            (None, Ok(selection)) => selection,
            (None, Err(error)) => {
                account_picker.set_selection_error(
                    PortalTabId(0),
                    Some(capture_gui_failure(
                        error,
                        "Could not select the initial Azure account",
                    )),
                );
                None
            }
        };
        let account_authentication = Arc::new(CredentialAuthenticationProvider::from_store(
            account_store.clone(),
        ));
        let (account_authentication_updates, _) =
            tokio::sync::watch::channel(Arc::clone(&account_authentication));
        let executor = executor.with_authentication(account_authentication.clone())?;
        let mut tabs = PortalTabs::default();
        let mut open_dirs: Vec<_> = egui_config.open_dirs.keys().cloned().collect();
        open_dirs.sort();
        for path in open_dirs {
            tabs.open_kept(PortalTabTarget::LocalPath(path));
        }
        tabs.select(0);
        let mut log_toast_cursor = 0;
        log_capture.records_since(&mut log_toast_cursor);
        let mut app = Self {
            executor,
            work_cache: GuiWorkCache::CallerOwned,
            azure_devops_organization_picker: AzureDevOpsOrganizationPicker::new(
                azure_devops_organization.as_ref(),
            ),
            azure_devops_license_updates: HashSet::new(),
            azure: PortalAzureContent {
                azure_devops_organization,
                ..PortalAzureContent::new(authentication, 0)
            },
            helix: PortalHelixContent::default(),
            agent_chat: AgentChat::default(),
            window_control,
            window_events: Default::default(),
            notebooks: NotebookRegistry::default(),
            canvases: CanvasLibrary::default(),
            background_window: false,
            canvas_command: None,
            nav_worker: Default::default(),
            mods: Default::default(),
            mods_landing_checked: false,

            operation_pages: Default::default(),
            azure_tab: tabs.active_id(),
            azure_tabs: HashMap::new(),
            next_account_generation: 1,
            account_picker,
            account_profiles: Default::default(),
            account_store,
            account_authentication,
            account_authentication_updates,
            account_manager: AzureAccountManager::default(),
            account_operation: None,
            account_sign_in_failure: None,
            tenant_manager: AzureTenantManager::default(),
            log_capture,
            log_view: LogView::default(),
            background_work_logs: None,
            log_toast_cursor,
            log_toasts: Vec::new(),
            active_work_snapshot: Vec::new(),
            activity_now: Instant::now(),
            pending_log_jumps: HashMap::new(),
            tabs,
            cross_window_drag: None,
            portal_addresses: HashMap::new(),
            work_item_leave: None,
            favorites: PortalFavorites::default(),
            favorites_preferences: BTreeMap::new(),
            portal_history: PortalHistory::default(),
            demo_workspace: None,
            demo_inventory: None,
            demo_workspace_epoch: 0,
            navigation: SidebarState::icons_only(),
            local_path_previews: Default::default(),
            tx,
            rx,
            egui_config,
            egui_config_auto_save: Default::default(),
            work_dirs_config,
            work_dirs_config_auto_save: Default::default(),
            work_tracker,
            shutdown_settings,
            app_info,
            #[cfg(windows)]
            windows_focus_sync: WindowsFocusSync::default(),
            window_placement: WindowPlacementTracker::new(
                AppDir::Config.join(WindowPlacement::DEFAULT_FILE_NAME),
                MIN_WINDOW_INNER_SIZE,
            ),
        };
        if let Some(account) = demo_account {
            let catalogue = app.account_store.load_for_account(account)?;
            app.set_demo_account(Some(account),catalogue)
                .wrap_err("Starting the saved demo session. Use `ct egui demo-mode clear` to clear the saved selection")?;
        }
        Ok(app)
    }

    #[cfg(test)]
    pub(crate) fn isolated(
        root: &std::path::Path,
        executor: &CloudTerrastodonExecutor,
    ) -> eyre::Result<Self> {
        let mut app = Self::from_settings(
            None,
            Ok(None),
            CloudTerrastodonAccountStore::new(root.join("accounts"))?,
            LogBuffer::new(),
            AppWorkTracker::new(),
            std::sync::mpsc::sync_channel(1).0,
            "Offline test".into(),
            executor,
            EguiConfig::default(),
            WorkDirsConfig::default(),
            WindowControl::channel().0,
        )?;
        app.executor = executor.clone();
        app.notebooks = NotebookRegistry::with_store(cloud_terrastodon_shell::NotebookStore::new(
            root.join("notebooks"),
        ));
        app.favorites.store = cloud_terrastodon_shell::FavoritesStore::new(root.join("favorites"));
        app.favorites.ready = true;
        Ok(app)
    }

    pub(crate) fn set_demo_account(
        &mut self,
        account: Option<CloudTerrastodonAccountId>,
        catalogue: CloudTerrastodonAccountCatalogue,
    ) -> eyre::Result<()> {
        let previous_demo = self
            .executor
            .account_scope()
            .map(|scope| scope.account_id());
        if previous_demo == account {
            self.egui_config.set_demo_account(account);
            return Ok(());
        }

        // A worker owns the authority it was launched with, as well as any
        // required completion work. Wait for those callbacks before swapping workspaces.
        self.work_tracker.prune()?;
        self.handle_messages();
        ensure!(
            self.work_tracker.is_empty()? && self.account_operation.is_none(),
            "Finish or cancel background work before changing demo mode."
        );
        ensure!(
            !self.canvases.has_draft(),
            "Finish saving or editing the drawing before changing demo mode."
        );
        self.sync_azure_content();
        self.favorites.drain()?;
        self.remember_favorites_preferences();
        self.favorites.clear_transient();

        if let Some(account) = account {
            let profile = catalogue
                .by_id(account)
                .wrap_err("The demo account is unavailable")?;
            let scope = CloudTerrastodonAccountScope::from(profile);
            let authentication = self
                .azure
                .authentication
                .filter(|selection| {
                    selection.account_id == account
                        && scope.tenant_id() == Some(selection.tenant_id)
                })
                .or_else(|| profile.azure_bearer_selection(AuthSource::Auto).ok());
            let executor = self
                .demo_workspace
                .as_ref()
                .map_or(&self.executor, |workspace| &workspace.executor)
                .with_authentication(self.account_authentication.clone())?
                .with_account_scope(scope);
            let mut tabs = PortalTabs::default();
            tabs.navigate_current(PortalTabTarget::Page(PortalPage::DemoMode));
            let workspace = PortalDemoWorkspace {
                favorites: std::mem::take(&mut self.favorites),
                executor: std::mem::replace(&mut self.executor, executor),
                tabs: std::mem::replace(&mut self.tabs, tabs),
                history: std::mem::take(&mut self.portal_history),
                chat: std::mem::replace(&mut self.agent_chat, AgentChat::for_demo_account(account)),
                canvases: std::mem::replace(&mut self.canvases, CanvasLibrary::demo(account)),
                notebooks: std::mem::replace(
                    &mut self.notebooks,
                    NotebookRegistry::for_demo_account(account),
                ),
                azure: std::mem::replace(
                    &mut self.azure,
                    PortalAzureContent::new(authentication, self.next_account_generation),
                ),
                azure_tabs: std::mem::take(&mut self.azure_tabs),
                organizations: std::mem::replace(
                    &mut self.azure_devops_organization_picker,
                    AzureDevOpsOrganizationPicker::new(None),
                ),
                helix: std::mem::take(&mut self.helix),
            };
            self.favorites.store =
                cloud_terrastodon_shell::FavoritesStore::for_demo_scope(Some(account));
            if self.demo_workspace.is_none() {
                self.demo_workspace = Some(Box::new(workspace));
            }
            self.next_account_generation += 1;
        } else if let Some(executor) = self
            .demo_workspace
            .as_ref()
            .map(|workspace| {
                // Demo sign-in or reload may have replaced the parked provider.
                workspace
                    .executor
                    .with_authentication(self.account_authentication.clone())
            })
            .transpose()?
            && let Some(workspace) = self.demo_workspace.take()
        {
            self.executor = executor;
            self.tabs = workspace.tabs;
            self.portal_history = workspace.history;
            self.favorites = workspace.favorites;
            self.agent_chat = workspace.chat;
            self.notebooks = workspace.notebooks;
            self.canvases = workspace.canvases;
            self.azure = workspace.azure;
            self.azure_tabs = workspace.azure_tabs;
            self.azure_devops_organization_picker = workspace.organizations;
            self.helix = workspace.helix;
        }

        self.demo_workspace_epoch += 1;
        self.load_favorites_preferences();
        self.favorites.reload = true;
        self.operation_pages.clear();
        self.egui_config.set_demo_account(account);
        self.azure_tab = self.tabs.active_id();
        if account.is_none()
            && let Some(previous_demo) = previous_demo
        {
            self.invalidate_azure_accounts(|content| {
                content
                    .authentication
                    .is_some_and(|selection| selection.account_id == previous_demo)
                    || content
                        .devops_pat_accounts
                        .values()
                        .any(|&selected| selected == previous_demo)
            });
        }
        self.azure_devops_license_updates.clear();
        self.local_path_previews.clear();
        self.pending_log_jumps.clear();
        self.background_work_logs = None;
        self.log_toasts.clear();
        self.log_capture.records_since(&mut self.log_toast_cursor);
        self.portal_addresses.clear();
        self.apply_demo_inventory(catalogue);
        Ok(())
    }

    pub(crate) fn initialize_window_placement(&mut self, cc: &CreationContext<'_>) {
        self.window_placement.initialize(cc);
    }

    pub(crate) fn restore_portal_history(&mut self, storage: Option<&dyn Storage>) {
        self.restore_favorites_preferences(storage);
        let history = PortalHistory::restore(storage);
        if let Some(workspace) = &mut self.demo_workspace {
            workspace.history = history;
        } else {
            self.portal_history = history;
        }
    }
    pub(crate) fn sync_azure_content(&mut self) {
        let tab = self.tabs.active_id();
        if self.azure_tab == tab {
            return;
        }
        let content = self.azure_tabs.remove(&tab).unwrap_or_else(|| {
            let content = self.azure.fork(self.next_account_generation);
            self.next_account_generation += 1;
            content
        });
        let previous = std::mem::replace(&mut self.azure, content);
        let previous_tab = std::mem::replace(&mut self.azure_tab, tab);
        self.azure_tabs.insert(previous_tab, previous);
    }

    pub(crate) fn seed_tab_content(&mut self, tab: PortalTabId, source: PortalTabId) {
        self.seed_helix_content(tab, source);
        // System Prompt is a shared page. Preserve the source chat for every
        // way of opening a new tab, including drops into another pane.
        if self.tabs.tab(tab).is_some_and(|tab| {
            matches!(
                tab.target(),
                PortalTabTarget::Page(PortalPage::AgentChatPrompt)
            )
        }) && let Some(thread) = self.agent_chat.selected.get(&source).copied()
        {
            self.agent_chat.selected.insert(tab, thread);
        }
        if self.azure_tab != tab && !self.azure_tabs.contains_key(&tab) {
            let content = self
                .azure_content_for_tab(source)
                .unwrap_or(&self.azure)
                .fork(self.next_account_generation);
            self.next_account_generation += 1;
            self.azure_tabs.insert(tab, content);
        }
    }

    pub(crate) fn azure_content_for_tab(&self, tab: PortalTabId) -> Option<&PortalAzureContent> {
        if self.azure_tab == tab {
            Some(&self.azure)
        } else {
            self.azure_tabs.get(&tab)
        }
    }

    pub(crate) fn azure_content_for_tab_mut(
        &mut self,
        tab: PortalTabId,
    ) -> Option<&mut PortalAzureContent> {
        self.tabs.tab(tab)?;
        if self.azure_tab == tab {
            Some(&mut self.azure)
        } else {
            self.azure_tabs.get_mut(&tab)
        }
    }

    pub(crate) fn azure_content_mut(&mut self, generation: u64) -> Option<&mut PortalAzureContent> {
        if self.azure.account_generation == generation {
            return Some(&mut self.azure);
        }
        self.azure_tabs
            .values_mut()
            .find(|content| content.account_generation == generation)
    }

    pub(crate) fn reset_azure_content_for_tab(&mut self, tab: PortalTabId) {
        let generation = self.next_account_generation;
        if let Some(content) = self.azure_content_for_tab_mut(tab) {
            content.reset_inventory(generation);
            self.next_account_generation += 1;
        }
    }

    pub(crate) fn invalidate_azure_accounts(
        &mut self,
        changed: impl Fn(&PortalAzureContent) -> bool,
    ) {
        self.tenant_manager.account_selection_changed();
        for content in std::iter::once(&mut self.azure).chain(self.azure_tabs.values_mut()) {
            if changed(content) {
                content.reset_inventory(self.next_account_generation);
                self.next_account_generation += 1;
            }
        }
    }

    pub fn navigate(&mut self, page: PortalPage) {
        self.navigate_tab(PortalTabTarget::Page(page));
    }

    pub fn navigate_tab(&mut self, target: PortalTabTarget) {
        self.navigate_tab_with(target, |_, _| {});
    }

    pub(crate) fn navigate_tab_with(
        &mut self,
        target: PortalTabTarget,
        configure: impl FnOnce(&mut Self, PortalTabId) + 'static,
    ) -> bool {
        self.sync_azure_content();
        let previous = self.tabs.active_id();
        if self
            .tabs
            .tab(previous)
            .is_some_and(|tab| tab.preview && tab.target() != &target)
        {
            self.confirm_work_item_leave([previous], move |app| {
                if app.select_tab_for_navigation(previous) {
                    app.navigate_tab_now(target, configure);
                }
            })
        } else {
            self.navigate_tab_now(target, configure);
            true
        }
    }

    pub(crate) fn navigate_tab_now(
        &mut self,
        target: PortalTabTarget,
        configure: impl FnOnce(&mut Self, PortalTabId),
    ) {
        let previous = self.tabs.active_id();
        let from_devops_list = matches!(
            self.tabs.active(),
            PortalTabTarget::Page(PortalPage::AzureDevOpsOrganizations)
        );
        // A new preview inherits just the previous target as its first visit,
        // regardless of that target's position in the source tab's history.
        let source = self.tabs.active().clone();
        self.record_navigation_scope(previous, &source);
        let previous_visit = self.navigation_visit(previous).cloned();
        if !self.tabs.open(target) {
            configure(self, previous);
            return;
        }
        self.sync_azure_content();
        if previous != self.tabs.active_id() {
            self.azure.navigation_visits.clear();
            if let Some(visit) = previous_visit {
                self.azure.navigation_visits.insert(0, visit);
            }
            self.seed_helix_content(self.tabs.active_id(), previous);
        }
        if previous == self.tabs.active_id() {
            self.azure.resource_search.clear();
        }
        if from_devops_list
            && let PortalTabTarget::AzureDevOpsOrganization { organization, .. } =
                self.tabs.active()
        {
            let organization = organization.as_ref().clone();
            self.seed_azure_devops_organization_account(self.tabs.active_id(), &organization);
        }
        configure(self, self.tabs.active_id());
        self.record_portal_visit();
        self.retain_open_tab_data();
    }

    pub(crate) fn navigate_current_tab(&mut self, target: PortalTabTarget) {
        if let PortalTabTarget::Chat {
            id,
            view: crate::chat_view::ChatView::Conversation,
        } = &target
        {
            self.agent_chat
                .follow_latest
                .insert(self.tabs.active_id(), *id);
        }
        if self.tabs.active() != &target {
            let tab = self.tabs.active_id();
            self.confirm_work_item_leave([tab], move |app| {
                if app.select_tab_for_navigation(tab) && app.tabs.navigate_current(target) {
                    app.record_portal_visit();
                    app.after_history_navigation();
                }
            });
        }
    }

    pub(crate) fn open_background_tab(&mut self, target: PortalTabTarget) -> PortalTabId {
        self.open_background_tab_with(target, |_, _| {})
    }

    pub(crate) fn open_background_tab_with(
        &mut self,
        target: PortalTabTarget,
        configure: impl FnOnce(&mut Self, PortalTabId),
    ) -> PortalTabId {
        self.open_background_tab_in_pane_with(target, self.tabs.active_pane(), configure)
    }

    pub(crate) fn open_background_tab_in_pane_with(
        &mut self,
        target: PortalTabTarget,
        pane: PortalPaneId,
        configure: impl FnOnce(&mut Self, PortalTabId),
    ) -> PortalTabId {
        let source = self.tabs.active_id();
        let tab = self.tabs.open_background_in_pane(target.clone(), pane);
        self.seed_tab_content(tab, source);
        if matches!(
            self.tabs.active(),
            PortalTabTarget::Page(PortalPage::AzureDevOpsOrganizations)
        ) && let PortalTabTarget::AzureDevOpsOrganization { organization, .. } = &target
        {
            self.seed_azure_devops_organization_account(tab, organization);
        }
        configure(self, tab);
        self.record_portal_visit_to(target, tab);
        tab
    }

    pub(crate) fn open_split_tab_with(
        &mut self,
        target: PortalTabTarget,
        destination: PortalPaneId,
        side: PortalSplitSide,
        source: Option<PortalTabId>,
        configure: impl FnOnce(&mut Self, PortalTabId),
    ) -> PortalTabId {
        let source = source.unwrap_or_else(|| self.tabs.active_id());
        let from_devops_list = self.tabs.tab(source).is_some_and(|tab| {
            matches!(
                tab.target(),
                PortalTabTarget::Page(PortalPage::AzureDevOpsOrganizations)
            )
        });
        let tab = self.tabs.open_in_split(target.clone(), destination, side);
        self.sync_azure_content();
        self.seed_tab_content(tab, source);
        if from_devops_list
            && let PortalTabTarget::AzureDevOpsOrganization { organization, .. } = &target
        {
            self.seed_azure_devops_organization_account(tab, organization);
        }
        configure(self, tab);
        self.record_portal_visit_to(target, tab);
        self.retain_open_tab_data();
        tab
    }

    pub(crate) fn open_pane_tab_with(
        &mut self,
        target: PortalTabTarget,
        destination: PortalPaneId,
        source: Option<PortalTabId>,
        configure: impl FnOnce(&mut Self, PortalTabId),
    ) -> PortalTabId {
        let source = source.unwrap_or_else(|| self.tabs.active_id());
        let from_devops_list = self.tabs.tab(source).is_some_and(|tab| {
            matches!(
                tab.target(),
                PortalTabTarget::Page(PortalPage::AzureDevOpsOrganizations)
            )
        });
        let tab = self.tabs.open_in_pane(target.clone(), destination);
        self.sync_azure_content();
        self.seed_tab_content(tab, source);
        if from_devops_list
            && let PortalTabTarget::AzureDevOpsOrganization { organization, .. } = &target
        {
            self.seed_azure_devops_organization_account(tab, organization);
        }
        configure(self, tab);
        self.record_portal_visit_to(target, tab);
        self.retain_open_tab_data();
        tab
    }

    pub(crate) fn open_new_window_tab_with(
        &mut self,
        target: PortalTabTarget,
        initial_position: Option<Pos2>,
        initial_size: Vec2,
        source: Option<PortalTabId>,
        configure: impl FnOnce(&mut Self, PortalTabId),
    ) -> PortalTabId {
        let source = source.unwrap_or_else(|| self.tabs.active_id());
        let from_devops_list = self.tabs.tab(source).is_some_and(|tab| {
            matches!(
                tab.target(),
                PortalTabTarget::Page(PortalPage::AzureDevOpsOrganizations)
            )
        });
        let _window = self
            .tabs
            .open_in_new_window(target.clone(), initial_position, initial_size);
        let tab = self.tabs.active_id();
        self.sync_azure_content();
        self.seed_tab_content(tab, source);
        if from_devops_list
            && let PortalTabTarget::AzureDevOpsOrganization { organization, .. } = &target
        {
            self.seed_azure_devops_organization_account(tab, organization);
        }
        configure(self, tab);
        self.record_portal_visit_to(target, tab);
        self.retain_open_tab_data();
        tab
    }

    pub fn current_page(&self) -> PortalPage {
        self.tabs.active().page()
    }

    pub(crate) fn retain_open_tab_data(&mut self) {
        self.sync_azure_content();
        self.azure_tabs.retain(|id, _| self.tabs.retains_tab(*id));
        self.portal_addresses
            .retain(|id, _| self.tabs.tab(*id).is_some());
        self.helix.retain_tabs(|id| self.tabs.retains_tab(id));
        self.account_picker
            .retain_tabs(|id| self.tabs.tab(id).is_some());
        self.pending_log_jumps
            .retain(|id, _| self.tabs.tab(*id).is_some());
        self.local_path_previews
            .retain(|path, _| self.tabs.has_local_path(path));
        for content in std::iter::once(&mut self.azure).chain(self.azure_tabs.values_mut()) {
            content.storage_account_browser.retain_open(&self.tabs);
            content.storage_explorer.retain_open(&self.tabs);
        }
    }

    pub(crate) fn open_azure_contents_mut(
        &mut self,
    ) -> impl Iterator<Item = &mut PortalAzureContent> {
        let tabs = &self.tabs;
        std::iter::once(&mut self.azure).chain(
            self.azure_tabs
                .iter_mut()
                .filter_map(move |(id, content)| tabs.tab(*id).map(|_| content)),
        )
    }

    pub(crate) fn pending_principal_lookups(&self) -> usize {
        std::iter::once(&self.azure)
            .chain(self.azure_tabs.values())
            .map(|content| content.scope_iam.principals.pending_count())
            .sum()
    }
    pub fn checkbox_for(&mut self, key: impl Hash + Debug) -> &mut bool {
        self.azure.checkboxes.entry(Id::new(key)).or_default()
    }
    pub fn enqueue_auto_save(&mut self) -> eyre::Result<()> {
        self.egui_config_auto_save.apply(
            &self.egui_config,
            &self.work_tracker,
            self.executor.cancellation(),
        )?;
        self.work_dirs_config_auto_save.apply(
            &self.work_dirs_config,
            &self.work_tracker,
            self.executor.cancellation(),
        )?;
        Ok(())
    }
    pub fn handle_messages(&mut self) {
        while let Ok(msg) = self.rx.try_recv() {
            match msg {
                AppboundWorkFinishedMessage::StateChange(state_mutator) => {
                    state_mutator.mutate_state(self);
                }
            }
        }
    }
}

impl App for MyApp {
    fn save(&mut self, storage: &mut dyn Storage) {
        self.save_favorites_preferences(storage);
        self.demo_workspace
            .as_ref()
            .map_or(&self.portal_history, |workspace| &workspace.history)
            .save(storage);
    }

    fn raw_input_hook(&mut self, ctx: &Context, input: &mut RawInput) {
        #[cfg(windows)]
        self.windows_focus_sync.sync(ctx, input);
        crate::window_capture::WindowCapture::on_input(input);
        AgentChatAttachment::note_paste_shortcut(ctx, input);
    }

    fn logic(&mut self, ctx: &Context, _frame: &mut eframe::Frame) {
        self.window_placement.sync_placement(ctx, Instant::now());
        cloud_terrastodon_shell::with_display_catalogue(self.mods.snapshot.clone(), || {
            self.poll_window_control(ctx)
        });
        if !crate::canvas::guard_window_close(self, ctx) {
            self.guard_work_item_window_close(ctx);
        }
    }

    fn ui(&mut self, ui: &mut Ui, _frame: &mut eframe::Frame) {
        self.window_placement.sync_frame(ui.ctx(), Instant::now());
        #[cfg(windows)]
        track_file_drop_position(ui.ctx(), _frame);
        self.mods.inventory(ui);
        if !self.mods_landing_checked
            && let Some(snapshot) = self.mods.snapshot.as_ref()
        {
            self.mods_landing_checked = true;
            if snapshot.attention().needs_update()
                && self.tabs.active() == &PortalTabTarget::Page(PortalPage::Home)
                && self.tabs.history().0.len() == 1
            {
                self.tabs
                    .replace_current(PortalTabTarget::Page(PortalPage::Mods));
            }
        }
        let pins = self
            .tabs
            .iter()
            .filter_map(|(_, tab, _)| match tab.target() {
                PortalTabTarget::Operation { owner, address } if tab.pinned => {
                    Some((owner.clone(), address.as_ref().clone()))
                }
                _ => None,
            })
            .collect();
        self.nav_worker.update(ui, self.mods.snapshot.clone(), pins);
        cloud_terrastodon_shell::with_display_catalogue(self.mods.snapshot.clone(), || {
            self.sync_azure_content();
            if self.executor.cancellation().is_cancelled() {
                ui.ctx()
                    .send_viewport_cmd(eframe::egui::ViewportCommand::Close);
            }
            self.poll_account_operation();
            self.tenant_manager.poll();
            self.handle_messages();
            if let Err(error) = self.work_tracker.prune() {
                let report = DiagnosticReport::new(error);
                error!(
                    error = report.as_error(),
                    "Could not inspect background work"
                );
            }
            if self.egui_config.demo_account.is_some() {
                ui.push_id(("demo-workspace", self.demo_workspace_epoch), |ui| {
                    self.draw_app(ui)
                });
            } else {
                self.draw_app(ui);
            }
            self.show_work_item_leave_prompt(ui);
            self.canvases.show_saving(ui);
            self.show_account_operation(ui.ctx());
            // Channel delivery does not wake eframe. Continue receiving results even
            // when the active page has no animated spinner or is showing other data.
            if self.azure.is_loading()
                || self.helix.is_loading()
                || self.azure_tabs.values().any(PortalAzureContent::is_loading)
                || self
                    .azure_devops_organization_picker
                    .is_loading_tracked_organizations()
                || self
                    .local_path_previews
                    .values()
                    .any(|preview| matches!(preview, Loadable::Loading { .. }))
            {
                ui.ctx().request_repaint_after(Duration::from_millis(100));
            }
            if let Err(error) = self.enqueue_auto_save() {
                let report = DiagnosticReport::new(error);
                error!(
                    error = report.as_error(),
                    "Could not enqueue configuration autosave"
                );
            }
        });
    }
    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {
        if let Err(error) = self.favorites.drain() {
            error!(%error,"Favorites write failed on exit");
        }
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
        for ws in self.notebooks.open.values_mut() {
            if let Err(error) = ws.flush_on_exit(deadline) {
                error!(notebook = %ws.id, %error, "Notebook write failed on exit");
            }
        }
        info!("Gracefully exiting");
        self.window_placement.flush_on_exit();
        if let Err(error) = self
            .shutdown_settings
            .send((self.egui_config.clone(), self.work_dirs_config.clone()))
        {
            error!(?error, "Could not hand off final configuration for saving");
        }
        self.executor
            .cancellation()
            .request_cancel("GUI window closed");
    }
}
