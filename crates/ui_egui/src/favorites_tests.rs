use crate::app::MyApp;
use crate::favorite_dialog::FavoriteDialog;
use crate::navigation_disposition::NavigationDisposition;
use crate::portal_page::PortalPage;
use crate::portal_tab_target::PortalTabTarget;
use cloud_terrastodon_auth::CloudTerrastodonAccountCatalogue;
use cloud_terrastodon_auth_types::AuthSource;
use cloud_terrastodon_auth_types::AzureDevOpsAuthSelection;
use cloud_terrastodon_auth_types::CloudTerrastodonAccountCredential;
use cloud_terrastodon_auth_types::CloudTerrastodonAccountProfile;
use cloud_terrastodon_auth_types::CloudTerrastodonAccountSession;
use cloud_terrastodon_azure::AzureTenantId;
use cloud_terrastodon_azure_devops::AzureDevOpsOrganizationUrl;
use cloud_terrastodon_azure_devops::AzureDevOpsProject;
use cloud_terrastodon_azure_devops::AzureDevOpsProjectState;
use cloud_terrastodon_azure_devops::AzureDevOpsProjectVisibility;
use cloud_terrastodon_azure_devops::AzureDevOpsWorkItem;
use cloud_terrastodon_cache::WorkCache;
use cloud_terrastodon_command::app_work::Loadable;
use cloud_terrastodon_execution::AnonymousAuthenticationProvider;
use cloud_terrastodon_execution::CloudTerrastodonExecutor;
use cloud_terrastodon_shell::FavoriteFolderId;
use cloud_terrastodon_shell::NavigationAddress;
use eframe::egui::Context;
use eframe::egui::Event;
use eframe::egui::Key;
use eframe::egui::Modifiers;
use eframe::egui::PointerButton;
use eframe::egui::Pos2;
use eframe::egui::RawInput;
use eframe::egui::Rect;
use eframe::egui::Shape;
use eframe::egui::Vec2;
use eyre::Result;
use jiff::Timestamp;
use std::path::Path;
use std::sync::Arc;
use std::time::Duration;
use std::time::Instant;
use teamy_cancellation::CancellationToken;
use uuid::Uuid;

fn loaded<T>(value: T) -> Loadable<T> {
    Loadable::Loaded {
        value,
        started_at: Instant::now(),
        finished_at: Instant::now(),
    }
}

pub(crate) fn workspace(root: &Path, executor: &CloudTerrastodonExecutor) -> Result<MyApp> {
    let mut app = MyApp::isolated(root, executor)?;
    let tenant_id = "cccccccc-cccc-4ccc-8ccc-cccccccccccc".parse::<AzureTenantId>()?;
    let org = "example".parse::<AzureDevOpsOrganizationUrl>()?;
    let mut accounts = Vec::new();
    for (alias, credential) in [
        (
            "first",
            CloudTerrastodonAccountCredential::AzureCli { tenant_id },
        ),
        (
            "second",
            CloudTerrastodonAccountCredential::AzureCli { tenant_id },
        ),
        (
            "third",
            CloudTerrastodonAccountCredential::AzureDevOpsPersonalAccessToken {
                organization: org.clone(),
            },
        ),
    ] {
        let mut account = CloudTerrastodonAccountProfile::new(
            Uuid::new_v4().to_string().parse()?,
            alias.parse()?,
            credential,
        );
        account.credentials[0].session = CloudTerrastodonAccountSession::Active {
            generation: Uuid::new_v4(),
        };
        accounts.push(account);
    }
    app.azure.authentication = Some(accounts[0].azure_bearer_selection(AuthSource::AzureCli)?);
    app.account_picker.catalogue = Ok(CloudTerrastodonAccountCatalogue {
        accounts,
        ..Default::default()
    });
    app.azure_devops_organization_picker.tracked_organizations = loaded(Vec::new());
    Ok(app)
}

pub(crate) fn supply_projects(app: &mut MyApp) -> Result<()> {
    let org = "example".parse()?;
    let scope = app.ready_azure_devops_authentication_for(&org).unwrap();
    let project = AzureDevOpsProject {
        abbreviation: None,
        default_team_image_url: None,
        description: None,
        id: "dddddddd-dddd-4ddd-8ddd-dddddddddddd".parse()?,
        name: "Platform".parse()?,
        last_update_time: Timestamp::from_second(90)?,
        revision: 1,
        state: AzureDevOpsProjectState::WellFormed,
        url: String::new(),
        visibility: AzureDevOpsProjectVisibility::Private,
    };
    app.azure
        .azure_devops_projects
        .publish(org, scope, loaded(Arc::new(vec![Arc::new(project)])));
    Ok(())
}

fn navigate(app: &mut MyApp, ctx: &Context) {
    ctx.run_ui(RawInput::default(), |ui| app.show_pending_navigation(ui))
        .textures_delta
        .clear();
}

#[tokio::test]
async fn favorites_paste_and_click_preserve_resolved_accounts_and_unchanged_links() -> Result<()> {
    CancellationToken::new()
        .with_async_scope(async |scope| {
            let executor = CloudTerrastodonExecutor::new(
                WorkCache::temporary()?,
                Arc::new(AnonymousAuthenticationProvider),
                scope,
            );
            let dir = tempfile::tempdir()?;
            let mut app = workspace(dir.path(), &executor)?;
            let first = app.azure.authentication.unwrap();
            let catalogue = app.account_picker.catalogue.as_ref().unwrap();
            let second = catalogue.accounts[1].azure_bearer_selection(AuthSource::AzureCli)?;
            let pat = AzureDevOpsAuthSelection::PersonalAccessToken {
                account_id: catalogue.accounts[2].id,
            };
            let ctx = Context::default();
            for text in [
                "https://dev.azure.com/example/Platform/_workitems/edit/42",
                concat!(
                    "https://portal.azure.com/#@cccccccc-cccc-4ccc-8ccc-cccccccccccc/",
                    "resource/subscriptions/aaaaaaaa-aaaa-4aaa-8aaa-aaaaaaaaaaaa/",
                    "resourceGroups/Review%28East%29/overview"
                ),
            ] {
                app.azure.authentication = Some(first);
                let address = app.parse_location(text)?;
                let (draft, id) =
                    app.favorites
                        .library
                        .add(FavoriteFolderId::Bar, "Review", address.clone())?;
                app.favorites.store.commit(draft)?;
                app.favorites.library = Arc::new(app.favorites.store.load()?);
                let bytes = app.favorites.library.encode()?;
                supply_projects(&mut app)?;
                app.submit_location(address, NavigationDisposition::Current, None);
                navigate(&mut app, &ctx);
                assert!(app.favorites.navigation.is_empty());
                let target = app.tabs.active().clone();
                let pinned = app.current_navigation_address().unwrap();
                assert_eq!(pinned.authentication(), Some(first.into()));
                assert_eq!(app.current_favorite_matches(), [id]);
                let second_start = app.open_pane_tab_with(
                    PortalTabTarget::Page(PortalPage::Home),
                    app.tabs.active_pane(),
                    None,
                    |_, _| {},
                );
                app.azure.authentication = Some(second);
                supply_projects(&mut app)?;
                app.submit_favorite(id, NavigationDisposition::Current);
                navigate(&mut app, &ctx);
                assert_eq!(app.tabs.active(), &target);
                assert_eq!(
                    app.current_navigation_address().unwrap().authentication(),
                    Some(second.into())
                );
                assert_eq!(app.favorites.library.encode()?, bytes);
                assert_eq!(
                    app.azure_content_for_tab(second_start)
                        .unwrap()
                        .authentication,
                    Some(second)
                );
                let second_tab = app.tabs.active_id();
                app.submit_location(
                    app.parse_location(&pinned.text()?)?,
                    NavigationDisposition::Current,
                    None,
                );
                navigate(&mut app, &ctx);
                assert_eq!(app.current_navigation_address(), Some(pinned.clone()));
                assert_ne!(app.tabs.active_id(), second_tab);
                assert_eq!(
                    app.azure_content_for_tab(second_tab)
                        .unwrap()
                        .authentication,
                    Some(second)
                );
                if pinned.organization().is_some() {
                    let scoped = pinned.with_scope(pat, None)?;
                    app.submit_location(scoped.clone(), NavigationDisposition::Current, None);
                    navigate(&mut app, &ctx);
                    assert_eq!(app.current_navigation_address(), Some(scoped));
                    let tab = app.tabs.active_id();
                    let history = app
                        .portal_history
                        .visible(app.azure.authentication, Some(tab));
                    assert_eq!(history.len(), 1);
                    assert_eq!(history[0].devops_authentication, Some(pat));
                    app.submit_location(pinned.clone(), NavigationDisposition::Current, None);
                    navigate(&mut app, &ctx);
                    assert_eq!(app.current_navigation_address(), Some(pinned));
                }
                let before = app.tabs.len();
                app.submit_favorite(id, NavigationDisposition::Background);
                app.favorites.library =
                    Arc::new(app.favorites.library.remove(&[id.into()], false)?);
                navigate(&mut app, &ctx);
                assert_eq!(app.tabs.len(), before);
                assert!(app.favorites.error.take().is_some());
            }
            eyre::Ok(())
        })
        .await
}

fn favorite_work_item() -> Result<AzureDevOpsWorkItem> {
    let mut item = AzureDevOpsWorkItem {
        id: "42".parse()?,
        rev: 4,
        url: "https://dev.azure.com/example/_apis/wit/workitems/42".parse()?,
        fields: Default::default(),
        relations: None,
        links: None,
        comment_version_ref: None,
        multiline_fields_format: Default::default(),
    };
    item.fields.title = Some("Server response".into());
    Ok(item)
}

#[tokio::test]
async fn favorites_history_and_unsaved_work_items_survive_scope_changes() -> Result<()> {
    CancellationToken::new()
        .with_async_scope(async |scope| {
            let executor = CloudTerrastodonExecutor::new(
                WorkCache::temporary()?,
                Arc::new(AnonymousAuthenticationProvider),
                scope,
            );
            let dir = tempfile::tempdir()?;
            let mut app = workspace(dir.path(), &executor)?;
            let ctx = Context::default();
            let first = app.azure.authentication.unwrap();
            let account_id = app.account_picker.catalogue.as_ref().unwrap().accounts[2].id;
            let authentication = AzureDevOpsAuthSelection::PersonalAccessToken { account_id };
            let organization: AzureDevOpsOrganizationUrl = "example".parse()?;
            let project = "dddddddd-dddd-4ddd-8ddd-dddddddddddd".parse()?;
            let id = "42".parse()?;
            let pinned = NavigationAddress::WorkItem {
                organization: organization.clone(),
                project,
                id,
                authentication,
            };
            let groups = NavigationAddress::Groups {
                authentication: first,
            };
            app.submit_location(pinned.clone(), NavigationDisposition::Current, None);
            navigate(&mut app, &ctx);
            let tab = app.tabs.active_id();
            assert!(app.tabs.tab(tab).unwrap().preview);
            let position = app.tabs.history().1;
            let item = favorite_work_item()?;
            let editor = app.azure.azure_devops_work_items.insert_editor(
                organization.clone(),
                project,
                id,
                authentication,
            );
            editor.publish_read(loaded(Arc::new(item)));
            editor.draft.as_mut().unwrap().title = "Local draft".into();
            assert_eq!(app.work_item_tab_status(tab), (true, false));
            let reviewed = app.reviewed_value(&pinned).unwrap();
            let reviewed = reviewed
                .peek_facet()
                .unwrap()
                .get::<Arc<AzureDevOpsWorkItem>>()?;
            assert_eq!(reviewed.rev, 4);
            assert_eq!(reviewed.fields.title.as_deref(), Some("Server response"));
            app.submit_location(groups.clone(), NavigationDisposition::Current, None);
            navigate(&mut app, &ctx);
            assert!(app.work_item_leave.take().is_some());
            assert_eq!(app.current_navigation_address(), Some(pinned.clone()));
            assert_eq!(app.work_item_tab_status(tab), (true, false));
            app.azure
                .azure_devops_work_items
                .get_mut(&organization, project, id, authentication)
                .unwrap()
                .draft = None;
            app.submit_location(groups.clone(), NavigationDisposition::Current, None);
            navigate(&mut app, &ctx);
            assert_eq!(app.current_navigation_address(), Some(groups.clone()));
            assert!(app.jump_portal_history(position));
            assert_eq!(app.current_navigation_address(), Some(pinned));
            assert!(app.jump_portal_history(position + 1));
            assert_eq!(app.current_navigation_address(), Some(groups));
            app.submit_location(
                NavigationAddress::Notebooks,
                NavigationDisposition::Background,
                None,
            );
            app.demo_workspace_epoch += 1;
            let count = app.tabs.len();
            navigate(&mut app, &ctx);
            assert_eq!(app.tabs.len(), count);
            eyre::Ok(())
        })
        .await
}

fn draw_favorites(
    ctx: &Context,
    app: &mut MyApp,
    events: Vec<Event>,
    width: f32,
    mut contents: impl FnMut(&mut MyApp, &mut eframe::egui::Ui),
) -> Vec<(String, Pos2)> {
    let mut frame = ctx.run_ui(
        RawInput {
            focused: true,
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(width, 630.))),
            events,
            ..Default::default()
        },
        |ui| {
            contents(app, ui);
            app.show_pending_navigation(ui);
            app.show_favorites_dialog(ui, app.tabs.active_window());
        },
    );
    frame.textures_delta.clear();
    let labels: Vec<_> = frame
        .shapes
        .iter()
        .filter_map(|s| match &s.shape {
            Shape::Text(t) => Some((t.galley.text().to_owned(), t.pos + t.galley.size() * 0.5)),
            _ => None,
        })
        .collect();
    assert!(
        !labels.iter().any(|(s, _)| s.contains("use of widget ID")),
        "{labels:?}"
    );
    labels
}

async fn click_favorite_control(
    draw: impl Fn(&mut MyApp, Vec<Event>) -> Vec<(String, Pos2)>,
    app: &mut MyApp,
    text: &str,
    button: PointerButton,
) {
    for _ in 0..90 {
        let labels = draw(app, Vec::new());
        if labels.iter().any(|(label, _)| label.starts_with(text)) {
            break;
        }
        tokio::time::sleep(Duration::from_millis(3)).await;
    }
    let labels = draw(app, Vec::new());
    // The location bar and foreground editor can both say "Portal URL".
    // Click the topmost control when the same label appears behind a modal.
    let pos = labels
        .iter()
        .rfind(|(label, _)| label.starts_with(text))
        .unwrap_or_else(|| panic!("missing {text} in {labels:?}"))
        .1;
    draw(app, vec![Event::PointerMoved(pos)]);
    for pressed in [true, false] {
        draw(
            app,
            vec![Event::PointerButton {
                pos,
                button,
                pressed,
                modifiers: Modifiers::NONE,
            }],
        );
    }
    draw(app, Vec::new());
}

#[tokio::test]
async fn favorites_editor_keeps_a_stale_draft_for_review_before_retry() -> Result<()> {
    CancellationToken::new()
        .with_async_scope(async |scope| {
            let executor = CloudTerrastodonExecutor::new(
                WorkCache::temporary()?,
                Arc::new(AnonymousAuthenticationProvider),
                scope,
            );
            let dir = tempfile::tempdir()?;
            let mut app = workspace(dir.path(), &executor)?;
            let ctx = Context::default();
            let store = app.favorites.store.clone();
            let (draft, id) = store.load()?.add(FavoriteFolderId::Bar, "Books", NavigationAddress::Notebooks)?;
            app.favorites.library = Arc::new(store.commit(draft)?);
            let draw = |app: &mut MyApp, events| {
                draw_favorites(&ctx, app, events, 720., |app, ui| app.poll_favorites(ui))
            };
            let settle = async |app:&mut MyApp| {
                for _ in 0..200 {
                    draw(app, Vec::new());
                    if !app.favorites.busy() {
                        return;
                    }
                    tokio::time::sleep(Duration::from_millis(4)).await;
                }
                panic!("Favorite worker did not finish");
            };
            settle(&mut app).await;
            app.edit_favorite(id);
            let window = app.tabs.active_window();
            let Some(FavoriteDialog::Edit(editor)) = app.favorites.dialogs.get_mut(&window) else {panic!("No draft")};
            editor.name = "Draft label".into();

            let external = store.load()?.edit(id, FavoriteFolderId::Other, "External edit", NavigationAddress::Organizations)?;
            store.commit(external)?;
            let click = async |app: &mut MyApp, label:&str| {
                click_favorite_control(draw, app, label, PointerButton::Primary).await;
                settle(app).await;
            };
            click(&mut app, "Done").await;
            assert!(app.favorites.error.is_some());
            assert_eq!(app.favorites.library.revision(),1);
            assert_eq!(store.load()?.favorite(id).unwrap().name,"External edit");
            click(&mut app, "Reload favorites").await;
            let labels = draw(&mut app, Vec::new());
            assert!(labels.iter().any(|(s,_)|s.contains("External edit")), "{labels:?}");
            assert_eq!(app.favorites.library.revision(),2);
            assert!(matches!(
                app.favorites.dialogs.get(&window),
                Some(FavoriteDialog::Edit(editor)) if editor.name == "Draft label" && editor.revision == 1
            ));
            click(&mut app, "Use the current revision").await;
            click(&mut app, "Done").await;
            assert!(app.favorites.dialogs.is_empty());
            let saved = store.load()?;
            assert_eq!(saved.revision(),3);
            assert_eq!(saved.favorite(id).unwrap().name,"Draft label");
            assert_eq!(saved.favorite(id).unwrap().address, NavigationAddress::Notebooks);
            click(&mut app, "Undo").await;
            let restored = store.load()?;
            assert_eq!(restored.revision(),4);
            assert_eq!(restored.favorite(id).unwrap().name,"External edit");
            assert_eq!(restored.parent(id.into()),Some(FavoriteFolderId::Other));
            assert_eq!(restored.favorite(id).unwrap().address, NavigationAddress::Organizations);
            eyre::Ok(())
        })
        .await
}

#[tokio::test]
async fn favorites_ambiguous_cached_project_names_require_an_explicit_identity() -> Result<()> {
    CancellationToken::new()
        .with_async_scope(async |scope| {
            let executor = CloudTerrastodonExecutor::new(
                WorkCache::temporary()?,
                Arc::new(AnonymousAuthenticationProvider),
                scope,
            );
            let dir = tempfile::tempdir()?;
            let mut app = workspace(dir.path(), &executor)?;
            supply_projects(&mut app)?;
            let link =
                app.parse_location("https://dev.azure.com/example/Platform/_workitems/edit/42")?;
            let org = link.organization().unwrap().clone();
            let account = app.ready_azure_devops_authentication_for(&org).unwrap();
            let first = app
                .azure
                .azure_devops_projects
                .get(&org, account)
                .as_loaded()
                .unwrap()[0]
                .clone();
            let mut other = first.as_ref().clone();
            other.id = "eeeeeeee-eeee-4eee-8eee-eeeeeeeeeeee".parse()?;
            other.name = "platform".parse()?;
            app.azure.azure_devops_projects.publish(
                org,
                account,
                loaded(Arc::new(vec![first, Arc::new(other)])),
            );
            assert!(app.loaded_location_project(&link, account).is_err());
            let previous = app.tabs.active().clone();
            app.submit_location(link, NavigationDisposition::Current, None);
            navigate(&mut app, &Context::default());
            assert_eq!(app.tabs.active(), &previous);
            assert!(app.favorites.navigation.contains_key(&app.tabs.active_id()));
            eyre::Ok(())
        })
        .await
}

#[tokio::test]
async fn favorites_quick_editor_preserves_its_location_and_the_other_window_draft() -> Result<()> {
    CancellationToken::new()
        .with_async_scope(async |scope| {
            let executor = CloudTerrastodonExecutor::new(
                WorkCache::temporary()?,
                Arc::new(AnonymousAuthenticationProvider),
                scope,
            );
            let dir = tempfile::tempdir()?;
            let mut app = workspace(dir.path(), &executor)?;
            let ctx = Context::default();
            egui_extras::install_image_loaders(&ctx);
            ctx.options_mut(|options| options.warn_on_id_clash = true);
            let original = app.tabs.active_window();
            app.open_new_window_tab_with(
                PortalTabTarget::Page(PortalPage::Notebooks),
                None,
                Vec2::new(1000., 600.),
                None,
                |_, _| {},
            );
            let other = app.tabs.active_window();
            app.favorite_tab(app.tabs.active_id(), None);
            assert!(app.favorites.dialogs.contains_key(&other));
            app.tabs.set_active_window_for_render(original);
            app.sync_azure_content();
            supply_projects(&mut app)?;
            let portable =
                app.parse_location("https://dev.azure.com/example/Platform/_workitems/edit/42")?;
            app.submit_location(portable.clone(), NavigationDisposition::Current, None);
            navigate(&mut app, &ctx);
            assert!(
                app.current_navigation_address()
                    .unwrap()
                    .authentication()
                    .is_some()
            );
            let draw = |app: &mut MyApp, events| {
                draw_favorites(&ctx, app, events, 1080., |app, ui| {
                    app.portal_browser_toolbar(ui, true);
                })
            };
            click_favorite_control(draw, &mut app, "☆", PointerButton::Primary).await;
            let labels = draw(&mut app, Vec::new());
            let title = labels.iter().find(|(s, _)| s == "Add favorite").unwrap().1;
            let star = labels.iter().find(|(s, _)| s == "☆").unwrap().1;
            assert!(
                title.x > 540. && title.y > star.y && title.y < star.y + 90.,
                "{labels:?}"
            );
            assert_eq!(app.favorites.dialogs.len(), 2, "{labels:?}");
            click_favorite_control(draw, &mut app, "Portal URL", PointerButton::Primary).await;
            click_favorite_control(draw, &mut app, "More…", PointerButton::Primary).await;
            let labels = draw(&mut app, Vec::new());
            assert!(
                labels.iter().any(|(label, _)| label == "Save"),
                "{labels:?}"
            );
            click_favorite_control(draw, &mut app, "Cancel", PointerButton::Primary).await;
            assert_eq!(app.favorites.store.load()?.revision(), 0);
            assert_eq!(app.favorites.dialogs.len(), 2);
            app.navigate_tab(PortalTabTarget::Page(PortalPage::Notebooks));
            click_favorite_control(draw, &mut app, "Done", PointerButton::Primary).await;
            app.favorites.drain()?;
            let saved = app.favorites.store.load()?;
            assert_eq!(saved.revision(), 1);
            assert_eq!(saved.matches(&portable).len(), 1);
            assert!(saved.matches(&NavigationAddress::Notebooks).is_empty());
            assert_eq!(app.favorites.dialogs.len(), 1);
            assert!(matches!(
                app.favorites.dialogs.get(&other),
                Some(FavoriteDialog::Edit(editor)) if editor.revision == 0
            ));
            eyre::Ok(())
        })
        .await
}

#[tokio::test]
async fn favorites_folder_popup_context_menu_and_overflow_open_independently() -> Result<()> {
    CancellationToken::new()
        .with_async_scope(async |scope| {
            let executor = CloudTerrastodonExecutor::new(
                WorkCache::temporary()?,
                Arc::new(AnonymousAuthenticationProvider),
                scope,
            );
            let dir = tempfile::tempdir()?;
            let mut app = workspace(dir.path(), &executor)?;
            let ctx = Context::default();
            egui_extras::install_image_loaders(&ctx);
            ctx.options_mut(|options| options.warn_on_id_clash = true);
            app.navigate_tab(PortalTabTarget::Page(PortalPage::Favorites));
            let bar = FavoriteFolderId::Bar;
            let (draft, reviews) = app.favorites.library.add_folder(bar, "Reviews")?;
            let (draft, nested) = draft.add_folder(reviews, "Subfolder")?;
            let (draft, _) = draft.add(nested, "Open notebooks", NavigationAddress::Notebooks)?;
            let (draft, _) = draft.add(
                bar,
                "A very long title to overflow the bar",
                NavigationAddress::Organizations,
            )?;
            let (draft, _) = draft.add(
                bar,
                "Saved groups",
                NavigationAddress::Groups {
                    authentication: app.azure.authentication.unwrap(),
                },
            )?;
            app.favorites.library = Arc::new(app.favorites.store.commit(draft)?);
            let draw = |app: &mut MyApp, events| {
                draw_favorites(&ctx, app, events, 365., |app, ui| {
                    app.portal_browser_toolbar(ui, true);
                })
            };
            click_favorite_control(draw, &mut app, "Reviews", PointerButton::Secondary).await;
            let labels = draw(&mut app, Vec::new());
            assert!(
                labels.iter().any(|(text, _)| text == "Rename"),
                "{labels:?}"
            );
            eframe::egui::Popup::close_all(&ctx);
            click_favorite_control(draw, &mut app, "Reviews", PointerButton::Primary).await;
            let labels = draw(&mut app, Vec::new());
            let pos = labels
                .iter()
                .find(|(label, _)| label == "Subfolder")
                .unwrap_or_else(|| panic!("folder failed to open in {labels:?}"))
                .1;
            draw(&mut app, vec![Event::PointerMoved(pos)]);
            click_favorite_control(draw, &mut app, "Open notebooks", PointerButton::Primary).await;
            assert_eq!(
                app.tabs.active(),
                &PortalTabTarget::Page(PortalPage::Notebooks)
            );
            click_favorite_control(draw, &mut app, "»", PointerButton::Primary).await;
            let labels = draw(&mut app, Vec::new());
            assert!(
                labels.iter().any(|(text, _)| text == "Saved groups"),
                "{labels:?}"
            );
            assert_eq!(
                labels.iter().filter(|(text, _)| text == "Reviews").count(),
                1
            );
            click_favorite_control(draw, &mut app, "Saved groups", PointerButton::Primary).await;
            assert_eq!(
                app.current_navigation_address(),
                Some(NavigationAddress::Groups {
                    authentication: app.azure.authentication.unwrap()
                })
            );
            eyre::Ok(())
        })
        .await
}

#[tokio::test]
async fn favorites_browse_uses_the_saved_work_item_and_returns_without_submitting() -> Result<()> {
    use crate::notebook_cell::notebook_input::NotebookInput;
    use crate::notebook_view::NotebookView;
    use crate::notebook_workspace::NotebookWorkspace;
    use cloud_terrastodon_execution::ExecutionOrigin;
    use cloud_terrastodon_registry::RegisteredShape;
    use cloud_terrastodon_shell::SolicitCommand;
    use facet::Facet;

    CancellationToken::new()
        .with_async_scope(async |scope| {
            let executor = CloudTerrastodonExecutor::new(
                WorkCache::temporary()?,
                Arc::new(AnonymousAuthenticationProvider),
                scope,
            );
            let dir = tempfile::tempdir()?;
            let mut app = workspace(dir.path(), &executor)?;
            let ctx = Context::default();
            egui_extras::install_image_loaders(&ctx);
            ctx.options_mut(|options| options.warn_on_id_clash = true);
            let portable =
                app.parse_location("https://dev.azure.com/example/Platform/_workitems/edit/42")?;
            let (draft, _) =
                app.favorites
                    .library
                    .add(FavoriteFolderId::Bar, "Request 42", portable.clone())?;
            app.favorites.library = Arc::new(app.favorites.store.commit(draft)?);
            let notebook = app
                .notebooks
                .store()
                .create("Review", ExecutionOrigin::User)?
                .id;
            let mut workspace = NotebookWorkspace::from_snapshot(
                &ctx,
                app.notebooks.store().snapshot(notebook, None)?,
            );
            workspace.add_cell(false);
            let (input, mut rx) = NotebookInput::new(SolicitCommand {
                name: "work-item".to_owned(),
                as_keyword: "as".to_owned(),
                target: RegisteredShape::from_shape(AzureDevOpsWorkItem::SHAPE),
            });
            workspace.cells[0].solicitation = Some(input);
            app.notebooks.open.insert(notebook, workspace);
            app.navigate_tab(NotebookView::Editor.target(notebook));
            let source = app.tabs.active_id();
            let draw = |app: &mut MyApp, events| {
                draw_favorites(&ctx, app, events, 960., |app, ui| {
                    let tab = app.tabs.active_id();
                    if tab == source {
                        let workspace = app.notebooks.open.get_mut(&notebook).unwrap();
                        workspace.cells[0].solicitation.as_mut().unwrap().show(
                            ui,
                            &workspace.variables,
                            Some(notebook),
                        );
                        app.handle_notebook_input_action(notebook, ui);
                    } else {
                        app.show_favorites_bar(ui);
                        app.show_notebook_return(ui, tab, &app.tabs.active().clone());
                    }
                })
            };
            let click = async |app: &mut MyApp, text: &str| {
                click_favorite_control(draw, app, text, PointerButton::Primary).await
            };
            click(&mut app, "Browse…").await;
            let browse = app.tabs.active_id();
            assert!(app.favorites.returns[&browse].browsing());
            supply_projects(&mut app)?;
            click(&mut app, "Request 42").await;
            let review = app.tabs.active_id();
            assert_ne!(review, browse);
            assert!(app.favorites.returns.contains_key(&review));
            assert!(!app.favorites.returns.contains_key(&browse));
            let Some(NavigationAddress::WorkItem {
                organization,
                project,
                id,
                authentication,
            }) = app.current_navigation_address()
            else {
                panic!("Expected the work item")
            };
            assert_eq!(app.favorites.library.matches(&portable).len(), 1);
            let saved = Arc::new(favorite_work_item()?);
            assert_eq!(saved.id, id);
            let editor = app.azure.azure_devops_work_items.insert_editor(
                organization,
                project,
                id,
                authentication,
            );
            editor.publish_read(loaded(Arc::clone(&saved)));
            editor.draft.as_mut().unwrap().title = "Unsent change".into();
            click(&mut app, "Store as variable and return").await;
            assert_eq!(app.tabs.active_id(), source);
            assert!(rx.try_recv().is_err());
            assert!(
                app.notebooks.open[&notebook]
                    .variables
                    .get("work-item")
                    .is_none()
            );
            click(&mut app, "Submit").await;
            let value = rx.try_recv()?;
            let typed = value
                .peek_facet()
                .unwrap()
                .get::<Arc<AzureDevOpsWorkItem>>()?;
            assert!(Arc::ptr_eq(typed, &saved));
            assert_eq!(app.work_item_tab_status(review), (true, false));
            eyre::Ok(())
        })
        .await
}

#[tokio::test]
async fn favorites_picker_review_store_and_submit_reach_the_original_notebook() -> Result<()> {
    use crate::notebook_cell::notebook_input::NotebookInput;
    use crate::notebook_view::NotebookView;
    use crate::notebook_workspace::NotebookWorkspace;
    use crate::reflected_value::tests::selected_entra_group_fixture;
    use cloud_terrastodon_azure::EntraGroupLookup;
    use cloud_terrastodon_execution::ExecutionOrigin;
    use cloud_terrastodon_registry::RegisteredShape;
    use cloud_terrastodon_shell::ShellEntraGroupSelection;
    use cloud_terrastodon_shell::SolicitCommand;
    use facet::Facet;

    CancellationToken::new()
        .with_async_scope(async |scope| {
            let executor = CloudTerrastodonExecutor::new(
                WorkCache::temporary()?,
                Arc::new(AnonymousAuthenticationProvider),
                scope,
            );
            let dir = tempfile::tempdir()?;
            let mut app = workspace(dir.path(), &executor)?;
            let ctx = Context::default();
            egui_extras::install_image_loaders(&ctx);
            ctx.options_mut(|options| options.warn_on_id_clash = true);
            let (_, group) = selected_entra_group_fixture()?;
            let auth = app.azure.authentication.unwrap();
            let address = NavigationAddress::selection([group.id], auth)?;
            let (draft, folder) = app
                .favorites
                .library
                .add_folder(FavoriteFolderId::Bar, "Reviews")?;
            let (draft, _) = draft.add(folder, "Review groups", address.clone())?;
            let (draft, _) = draft.add(
                folder,
                "Request 42",
                "https://dev.azure.com/example/Platform/_workitems/edit/42".parse()?,
            )?;
            app.favorites.store.commit(draft)?;
            app.favorites.library = Arc::new(app.favorites.store.load()?);
            app.favorites.preferences.bar_visible = false;
            let notebook = app
                .notebooks
                .store()
                .create("Group access", ExecutionOrigin::User)?
                .id;
            let mut workspace = NotebookWorkspace::from_snapshot(
                &ctx,
                app.notebooks.store().snapshot(notebook, None)?,
            );
            workspace.add_cell(false);
            let (input, mut rx) = NotebookInput::new(SolicitCommand {
                name: "checked-groups".to_owned(),
                as_keyword: "as".to_owned(),
                target: RegisteredShape::from_shape(<ShellEntraGroupSelection>::SHAPE),
            });
            workspace.cells[0].solicitation = Some(input);
            app.notebooks.open.insert(notebook, workspace);
            app.navigate_tab(NotebookView::Editor.target(notebook));
            let source = app.tabs.active_id();
            let draw = |app: &mut MyApp, events| {
                draw_favorites(&ctx, app, events, 920., |app, ui| {
                    let tab = app.tabs.active_id();
                    if tab == source {
                        let workspace = app.notebooks.open.get_mut(&notebook).unwrap();
                        let input = workspace.cells[0].solicitation.as_mut().unwrap();
                        input.show(ui, &workspace.variables, Some(notebook));
                        app.handle_notebook_input_action(notebook, ui);
                    } else {
                        app.show_notebook_return(ui, tab, &app.tabs.active().clone());
                    }
                })
            };
            let click = async |app: &mut MyApp, text: &str| {
                click_favorite_control(draw, app, text, PointerButton::Primary).await
            };
            click(&mut app, "Favorites…").await;
            assert!(matches!(
                app.favorites.dialogs.get(&app.tabs.active_window()),
                Some(FavoriteDialog::Pick(_))
            ));
            click(&mut app, "Review groups").await;
            assert_ne!(app.tabs.active_id(), source);
            assert_eq!(app.current_navigation_address(), Some(address.clone()));
            assert!(app.favorites.returns.contains_key(&app.tabs.active_id()));
            // Changing accounts in the original notebook cancels this handoff,
            // even when the review tab still has the original credentials.
            app.reset_azure_content_for_tab(source);
            let labels = draw(&mut app, Vec::new());
            assert!(app.favorites.returns.is_empty());
            assert!(!labels.iter().any(|(label, _)| label.contains("and return")));
            assert!(
                app.notebooks.open[&notebook]
                    .variables
                    .get("temp1")
                    .is_none()
            );
            assert!(app.select_tab_for_navigation(source));
            click(&mut app, "Favorites…").await;
            click(&mut app, "Review groups").await;
            assert_ne!(app.tabs.active_id(), source);
            assert!(app.favorites.returns.contains_key(&app.tabs.active_id()));
            app.azure.group_reviews.insert(
                vec![group.id],
                loaded(vec![EntraGroupLookup::Missing(group.id)]),
            );
            assert!(app.reviewed_value(&address).is_none());
            app.azure.group_reviews.insert(
                vec![group.id],
                loaded(vec![EntraGroupLookup::Found(group.clone())]),
            );
            click(&mut app, "Store selection as variable and return").await;
            assert_eq!(app.tabs.active_id(), source);
            assert!(app.favorites.returns.is_empty());
            assert!(
                app.notebooks.open[&notebook]
                    .variables
                    .get("temp1")
                    .is_some()
            );
            assert!(
                app.notebooks.open[&notebook]
                    .variables
                    .get("checked-groups")
                    .is_none()
            );
            assert!(rx.try_recv().is_err());
            click(&mut app, "Submit").await;
            let value = rx.try_recv()?;
            let selection = value
                .peek_facet()
                .unwrap()
                .get::<ShellEntraGroupSelection>()?;
            assert_eq!(
                facet_json::to_string(selection)?,
                facet_json::to_string(&ShellEntraGroupSelection::new(auth, vec![group]))?
            );
            eyre::Ok(())
        })
        .await
}

#[tokio::test]
async fn favorites_shortcuts_require_exact_modifiers_and_preserve_dialog_cancel() -> Result<()> {
    CancellationToken::new()
        .with_async_scope(async |scope| {
            let executor = CloudTerrastodonExecutor::new(
                WorkCache::temporary()?,
                Arc::new(AnonymousAuthenticationProvider),
                scope,
            );
            let dir = tempfile::tempdir()?;
            let mut app = workspace(dir.path(), &executor)?;
            let ctx = Context::default();
            app.navigate_tab(PortalTabTarget::Page(PortalPage::Notebooks));
            let press = |app: &mut MyApp, key, modifiers: Modifiers, repeat| {
                ctx.run_ui(
                    RawInput {
                        focused: true,
                        events: vec![
                            Event::Key {
                                key,
                                physical_key: None,
                                pressed: true,
                                repeat,
                                modifiers,
                            },
                            Event::Key {
                                key,
                                physical_key: None,
                                pressed: false,
                                repeat: false,
                                modifiers,
                            },
                        ],
                        ..Default::default()
                    },
                    |ui| app.favorite_shortcuts(ui),
                )
                .textures_delta
                .clear();
            };
            let show = Modifiers::CTRL | Modifiers::SHIFT;
            press(&mut app, Key::B, show | Modifiers::ALT, false);
            assert!(app.favorites.preferences.bar_visible);
            press(&mut app, Key::B, show, false);
            assert!(!app.favorites.preferences.bar_visible);
            press(&mut app, Key::D, Modifiers::CTRL, false);
            assert!(matches!(
                app.favorites.dialogs.remove(&app.tabs.active_window()),
                Some(FavoriteDialog::Edit(_))
            ));
            assert_eq!(app.favorites.store.load()?.revision(), 0);
            let (draft, id) = app.favorites.library.add(
                FavoriteFolderId::Bar,
                "Books",
                NavigationAddress::Notebooks,
            )?;
            app.favorites.library = Arc::new(app.favorites.store.commit(draft)?);
            press(&mut app, Key::D, Modifiers::CTRL, false);
            app.favorites.drain()?;
            assert!(app.favorites.store.load()?.favorite(id).is_none());
            assert!(app.favorites.undo.as_ref().unwrap().favorite(id).is_some());
            eyre::Ok(())
        })
        .await
}
