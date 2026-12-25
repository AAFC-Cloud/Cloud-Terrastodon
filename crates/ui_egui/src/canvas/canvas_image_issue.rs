use super::canvas_textures::CanvasTextures;
use cloud_terrastodon_excalidraw::CanvasAssetDigest;
use cloud_terrastodon_excalidraw::ExcalidrawElementId;
use eframe::egui::Label;
use eframe::egui::RichText;
use eframe::egui::ScrollArea;
use eframe::egui::Ui;

/// Report a failed visible image even when a reduced level could be painted.
/// Look up the full decoder message only while the menu is open.
pub(super) struct CanvasImageIssue {
    pub element: ExcalidrawElementId,
    pub digest: Option<CanvasAssetDigest>,
}

impl CanvasImageIssue {
    fn status(&self, textures: &CanvasTextures) -> &'static str {
        if self
            .digest
            .as_ref()
            .is_some_and(|key| textures.resident(key).is_some())
        {
            "Preview only"
        } else {
            "Image unavailable"
        }
    }

    fn reason<'a>(&self, textures: &'a CanvasTextures) -> &'a str {
        self.digest
            .as_ref()
            .and_then(|key| textures.error(key))
            .unwrap_or(
                "No supported embedded image data. CT does not load external image addresses.",
            )
    }

    pub fn menu(ui: &mut Ui, issues: &[Self], textures: &mut CanvasTextures) -> bool {
        if issues.is_empty() {
            return false;
        }
        let count = issues.len();
        let title = if count == 1 {
            "1 image issue".to_owned()
        } else {
            format!("{count} image issues")
        };
        let mut retry = false;
        ui.menu_button(
            RichText::new(title).color(ui.visuals().warn_fg_color),
            |ui| {
                let space = ui.ctx().content_rect();
                ui.set_width((space.width() - 48.).clamp(168., 372.));
                ui.strong("Images in this view");
                ui.separator();
                ScrollArea::vertical()
                    .max_height(space.height() * 0.42)
                    .show(ui, |ui| {
                        for issue in issues {
                            ui.label(RichText::new(issue.status(textures)).strong());
                            ui.add(
                                Label::new(
                                    RichText::new(format!("Element {}", issue.element.0)).weak(),
                                )
                                .wrap(),
                            );
                            ui.add(Label::new(issue.reason(textures)).wrap());
                            ui.add_space(6.);
                        }
                    });
                if issues.iter().any(|issue| issue.digest.is_some())
                    && ui.button("Retry visible images").clicked()
                {
                    for key in issues.iter().filter_map(|issue| issue.digest.as_ref()) {
                        textures.retry_image(key);
                    }
                    ui.close();
                    ui.ctx().request_repaint();
                    retry = true;
                }
            },
        );
        retry
    }
}
