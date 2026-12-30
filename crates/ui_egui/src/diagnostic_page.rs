use crate::app::MyApp;
use crate::artifact_preview::ArtifactPreview;
use crate::diagnostic_artifacts::show_artifacts;
use crate::diagnostic_view::DiagnosticView;
use crate::icons::page_icon;
use crate::portal_log_ui::level_text;
use crate::portal_log_ui::log_record_text;
use crate::portal_log_ui::log_time_text;
use crate::portal_log_ui::show_record_fields;
use crate::portal_page::PortalPage;
use crate::portal_tab_open::PortalTabOpen;
use crate::portal_tab_target::PortalTabTarget;
use crate::registry_view::RegistryView;
use crate::scope_navigation::navigation_tile;
use cloud_terrastodon_azure::ResourceGraphEntryDeserializeError;
use cloud_terrastodon_cache::ArtifactFailure;
use cloud_terrastodon_registry::RegisteredShape;
use eframe::egui::CentralPanel;
use eframe::egui::Color32;
use eframe::egui::Context;
use eframe::egui::Frame;
use eframe::egui::Id;
use eframe::egui::Label;
use eframe::egui::ScrollArea;
use eframe::egui::Ui;
use std::collections::VecDeque;
use std::sync::Arc;
use teamy_tracing::DiagnosticReport;
use teamy_tracing::capture::LogRecord;
use teamy_tracing::capture::LogValue;
use teamy_tracing::gui::DiagnosticReportView;
use uuid::Uuid;

/// Retain only explicitly opened snapshots, independently of log rotation.
/// Portal URLs and history refer to these by opaque session IDs.
pub(crate) enum DiagnosticPage {
    Error(DiagnosticReport),
    Log(LogRecord),
}

type Snapshots = VecDeque<(Uuid, Arc<DiagnosticPage>)>;

fn artifact(report: &DiagnosticReport) -> Option<&ArtifactFailure> {
    report
        .report
        .downcast_ref::<ArtifactFailure>()
        .filter(|error| error.directory().is_some())
}

fn reports(record: &LogRecord) -> impl Iterator<Item = &DiagnosticReport> {
    record
        .fields
        .iter()
        .chain(record.spans.iter().flat_map(|span| &span.fields))
        .filter_map(|(_, value)| match value {
            LogValue::Report(report) => Some(report),
            LogValue::Text(_) => None,
        })
}

fn redacted_copy(ui: &mut Ui, text: impl FnOnce() -> String) {
    if ui
        .button("Copy without artifact path")
        .on_hover_text(
            "Omits the retained output directory. Review other error details before sharing.",
        )
        .clicked()
    {
        ui.ctx().copy_text(text());
    }
}

pub(crate) fn show_diagnostic(ui: &mut Ui, report: &DiagnosticReport) {
    ui.horizontal_wrapped(|ui| {
        if ui.link("Open error details").clicked() {
            DiagnosticPage::Error(report.clone()).request(ui, false);
        }
        if let Some(failure) = artifact(report) {
            if ui.link("Artifacts").clicked() {
                DiagnosticPage::Error(report.clone()).request(ui, true);
            }
            redacted_copy(ui, || failure.without_directory(&report.to_string()));
        }
    });
    DiagnosticReportView::new(report).show(ui);
}

pub(crate) fn full_report(ui: &mut Ui, report: &DiagnosticReport) {
    Frame::new()
        .fill(Color32::from_gray(30))
        .inner_margin(10.)
        .show(ui, |ui| {
            ui.add(
                Label::new(DiagnosticReportView::new(report).layout_job())
                    .selectable(true)
                    .wrap(),
            );
        });
}

impl DiagnosticPage {
    fn request(self, ui: &Ui, artifacts: bool) {
        let id = Uuid::new_v4();
        ui.data_mut(|data| {
            let pages = data.get_temp_mut_or_default::<Snapshots>(Id::new("diagnostic-pages"));
            pages.push_front((id, Arc::new(self)));
            pages.truncate(32);
            data.insert_temp(Id::new("open-diagnostic"), (id, artifacts));
        });
    }

    pub(crate) fn apply_pending(app: &mut MyApp, ctx: &Context) {
        if let Some((id, artifacts)) =
            ctx.data_mut(|data| data.remove_temp::<(Uuid, bool)>(Id::new("open-diagnostic")))
        {
            PortalTabOpen::Current(PortalTabTarget::Diagnostic {
                id,
                view: if artifacts {
                    DiagnosticView::Artifacts
                } else {
                    DiagnosticView::Details
                },
            })
            .apply(app);
            ctx.request_repaint();
        }
    }

    pub(crate) fn log_actions(ui: &mut Ui, record: &LogRecord) {
        ui.horizontal_wrapped(|ui| {
            if ui.link("Open log details").clicked() {
                Self::Log(record.clone()).request(ui, false);
            }
            if reports(record).any(|r| artifact(r).is_some()) {
                if ui.link("Artifacts").clicked() {
                    Self::Log(record.clone()).request(ui, true);
                }
                redacted_copy(ui, || Self::Log(record.clone()).redacted());
            }
        });
    }

    fn text(&self) -> String {
        match self {
            Self::Error(error) => error.to_string(),
            Self::Log(record) => log_record_text(record),
        }
    }

    fn failures(&self) -> Vec<&ArtifactFailure> {
        match self {
            Self::Error(error) => artifact(error).into_iter().collect(),
            Self::Log(record) => reports(record).filter_map(artifact).collect(),
        }
    }

    fn redacted(&self) -> String {
        self.failures()
            .into_iter()
            .fold(self.text(), |text, failure| {
                failure.without_directory(&text)
            })
    }

    pub(crate) fn show(app: &mut MyApp, ui: &mut Ui, id: Uuid, view: DiagnosticView) {
        if app.egui_config.demo_mode {
            ui.label("Diagnostic details are hidden in demo mode.");
            return;
        }
        let Some(page) = ui.data_mut(|data| {
            data.get_temp_mut_or_default::<Snapshots>(Id::new("diagnostic-pages"))
                .iter()
                .find(|(key, _)| *key == id)
                .map(|(_, snapshot)| Arc::clone(snapshot))
        }) else {
            ui.label("This diagnostic has expired. Reopen it from the source page or log.");
            return;
        };
        let failures = page.failures();
        let artifacts = matches!(
            view,
            DiagnosticView::Artifacts | DiagnosticView::Entry { .. }
        );
        let reports: Vec<_> = match page.as_ref() {
            Self::Error(r) => vec![r],
            Self::Log(record) => reports(record).collect(),
        };
        let mut entries = Vec::new();
        for report in reports {
            let attempt = artifact(report)
                .and_then(|f| failures.iter().position(|other| std::ptr::eq(*other, f)));
            for cause in report.report.chain() {
                if let Some(entry) = cause.downcast_ref::<ResourceGraphEntryDeserializeError>() {
                    entries.push((entry, attempt));
                }
            }
        }
        let pane = app.tabs.active_pane();
        let mut sidebar = app.tabs.pane_resource_navigation(pane);
        let open = sidebar.show_resource(
            ui,
            "Diagnostic navigation",
            180.,
            Frame::NONE,
            |ui, expanded| {
                let mut open = navigation_tile(
                    ui,
                    "Details",
                    page_icon(PortalPage::Logs),
                    view == DiagnosticView::Details,
                    expanded,
                    || PortalTabTarget::Diagnostic {
                        id,
                        view: DiagnosticView::Details,
                    },
                );
                if !failures.is_empty() {
                    open = navigation_tile(
                        ui,
                        "Artifacts",
                        page_icon(PortalPage::WorkDirs),
                        artifacts,
                        expanded,
                        || PortalTabTarget::Diagnostic {
                            id,
                            view: DiagnosticView::Artifacts,
                        },
                    )
                    .or(open);
                }
                if !entries.is_empty() {
                    open = navigation_tile(
                        ui,
                        "Inspection",
                        page_icon(PortalPage::Registry),
                        view == DiagnosticView::Inspection,
                        expanded,
                        || PortalTabTarget::Diagnostic {
                            id,
                            view: DiagnosticView::Inspection,
                        },
                    )
                    .or(open);
                }
                open
            },
        );
        app.tabs.set_pane_resource_navigation(pane, sidebar);
        if open.is_some_and(|open| open.apply(app)) {
            return;
        }
        CentralPanel::default()
            .frame(Frame::NONE.inner_margin(14.))
            .show(ui, |ui| {
                ui.horizontal_wrapped(|ui| {
                    ui.heading(view.title());
                    if !failures.is_empty() {
                        redacted_copy(ui, || page.redacted());
                    }
                    if ui.button("Copy full details").clicked() {
                        ui.ctx().copy_text(page.text());
                    }
                });
                ui.separator();
                if artifacts {
                    show_artifacts(ui, id, &failures, view);
                } else {
                    for (entry, attempt) in entries {
                        let target = RegisteredShape::from_shape(entry.target);
                        let target = target.wrapped_type().unwrap_or(target);
                        let open = ui
                            .horizontal_wrapped(|ui| {
                                ui.label("Failed to deserialize");
                                let mut open = None;
                                let label = format!("Entry {}", entry.index());
                                if let Some(attempt) = attempt {
                                    open = PortalTabOpen::from_navigation_response(
                                        &ui.link(label),
                                        || PortalTabTarget::Diagnostic {
                                            id,
                                            view: DiagnosticView::Entry {
                                                attempt,
                                                index: entry.index(),
                                            },
                                        },
                                    );
                                } else {
                                    ui.label(label);
                                }
                                ui.label("as");
                                PortalTabOpen::from_navigation_response(
                                    &ui.link(target.shape().type_name().to_string()),
                                    || RegistryView::Definition(target).target(),
                                )
                                .or(open)
                            })
                            .inner;
                        if let Some(open) = open {
                            open.apply(app);
                            return;
                        }
                        if view == DiagnosticView::Inspection {
                            ui.weak(
                                "Reconstructed Resource Graph row · may contain sensitive data",
                            );
                            let key = ui.make_persistent_id((id, attempt, entry.index()));
                            let preview = ui.data_mut(|d| {
                                d.get_temp_mut_or_insert_with::<Arc<ArtifactPreview>>(key, || {
                                    Arc::new(ArtifactPreview::new(entry.entry_json().as_bytes()))
                                })
                                .clone()
                            });
                            preview.show(ui, key, None);
                        }
                    }
                    if view == DiagnosticView::Inspection {
                        return;
                    }
                    ScrollArea::vertical()
                        .id_salt(id)
                        .show(ui, |ui| match page.as_ref() {
                            Self::Error(report) => full_report(ui, report),
                            Self::Log(record) => {
                                ui.strong(format!(
                                    "{} · {}",
                                    log_time_text(record),
                                    level_text(record.level)
                                ));
                                show_record_fields(ui, record, true);
                            }
                        });
                }
            });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use cloud_terrastodon_cache::ArtifactObservation;
    use cloud_terrastodon_cache::ArtifactRetention;
    use cloud_terrastodon_cache::ArtifactSet;
    use cloud_terrastodon_cache::AuthPartition;
    use cloud_terrastodon_cache::CacheKey;
    use cloud_terrastodon_cache::CacheOperationOwner;
    use cloud_terrastodon_cache::CacheScope;
    use cloud_terrastodon_cache::ExecutorKind;
    use cloud_terrastodon_cache::NonEmptyString;
    use cloud_terrastodon_cache::WorkCache;
    use std::time::Duration;
    use std::time::SystemTime;
    use teamy_cancellation::CancellationToken;
    use teamy_tracing::capture::LogLevel;

    #[tokio::test]
    async fn diagnostic_page_redacts_source_and_worker_log() -> eyre::Result<()> {
        CancellationToken::new()
            .with_async_scope(async |scope| {
                let cache = WorkCache::temporary()?;
                let entry = cache.artifacts::<String>(
                    ExecutorKind::Rest,
                    CacheKey {
                        scope: CacheScope::try_from_components(["synthetic", "read"])?,
                        valid_for: Duration::ZERO,
                    },
                    CacheOperationOwner::of::<String>(),
                    AuthPartition::new("synthetic-session")?,
                    NonEmptyString::new("synthetic-request")?,
                    ArtifactRetention::Full,
                )?;
                let stored = entry
                    .begin_attempt(Default::default(), &scope)
                    .await?
                    .unwrap()
                    .finish(
                        ArtifactSet {
                            payload: b"private content".to_vec(),
                            diagnostics: Default::default(),
                        },
                        ArtifactObservation::now(),
                        &scope,
                    )
                    .await?;
                let report = DiagnosticReport::new(
                    eyre::eyre!("unknown field")
                        .wrap_err(ArtifactFailure::new("decode failed".into(), Some(stored)))
                        .wrap_err("worker"),
                );
                let record = LogRecord {
                    timestamp: SystemTime::UNIX_EPOCH,
                    level: LogLevel::Error,
                    target: Arc::from("test"),
                    message: Arc::from("Background work failed"),
                    fields: vec![("error".into(), LogValue::Report(report.clone()))],
                    spans: vec![],
                    file: None,
                    line: None,
                };
                for page in [DiagnosticPage::Error(report), DiagnosticPage::Log(record)] {
                    assert_eq!(page.failures().len(), 1);
                    assert!(page.text().contains("artifacts-v2"));
                    let text = page.redacted();
                    assert!(text.contains("unknown field"));
                    assert!(!text.contains("artifacts-v2"));
                    assert!(!text.contains("private content"));
                }
                Ok(())
            })
            .await
    }

    #[test]
    fn navigation_retains_only_recent_session_snapshots() {
        let ctx = Context::default();
        let mut output = ctx.run_ui(Default::default(), |ui| {
            for index in 0..33 {
                DiagnosticPage::Error(DiagnosticReport::new(eyre::eyre!("example {index}")))
                    .request(ui, false);
            }
        });
        output.textures_delta.clear();
        ctx.data_mut(|data| {
            let (id, artifacts) = data
                .remove_temp::<(Uuid, bool)>(Id::new("open-diagnostic"))
                .unwrap();
            assert!(!artifacts);
            let pages = data
                .get_temp::<Snapshots>(Id::new("diagnostic-pages"))
                .unwrap();
            assert_eq!(pages.len(), 32);
            assert_eq!(pages[0].0, id);
            assert!(pages[0].1.text().contains("example 32"));
        });
    }

    #[test]
    fn failed_graph_row_links_to_the_unwrapped_registry_type() -> eyre::Result<()> {
        use cloud_terrastodon_azure::AzureStorageAccount;
        use cloud_terrastodon_azure::ResourceGraphData;
        use facet::Facet;
        let table: ResourceGraphData = facet_json::from_str(
            r#"{"columns":[{"name":"name","type":"string"}],"rows":[["synthetic"]]}"#,
        )?;
        let report = table
            .into_records::<Arc<AzureStorageAccount>>()
            .unwrap_err()
            .wrap_err("transforming data");
        let error = report
            .chain()
            .find_map(|e| e.downcast_ref::<ResourceGraphEntryDeserializeError>())
            .unwrap();
        let shape = RegisteredShape::from_shape(error.target);
        assert_eq!(
            shape.wrapped_type(),
            Some(RegisteredShape::from_shape(AzureStorageAccount::SHAPE))
        );
        assert_eq!(error.index(), 0);
        Ok(())
    }

    #[test]
    fn diagnostic_page_ignores_paths_in_untrusted_text() {
        let report = DiagnosticReport::new(eyre::eyre!("failed; artifacts: Some(\"/tmp/fake\")"));
        assert!(DiagnosticPage::Error(report).failures().is_empty());
    }
}
