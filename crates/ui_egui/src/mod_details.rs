use crate::portal_tab_open::PortalTabOpen;
use crate::reflected_table_row_details::ReflectedTableRowDetails;
use crate::reflected_value::ReflectedValue;
use cloud_terrastodon_mods::{InventoryRow, Snapshot};
use eframe::egui::{ScrollArea, Ui};

pub(crate) struct ModDetails<'a>(pub &'a Snapshot);

impl<'row> ReflectedTableRowDetails<'row> for ModDetails<'_> {
    fn height(&self, _: ReflectedValue<'row>) -> f32 {
        184.0
    }

    fn show(
        &mut self,
        ui: &mut Ui,
        value: ReflectedValue<'row>,
        height: f32,
    ) -> Option<PortalTabOpen> {
        let row = value.get::<InventoryRow>()?;
        let Ok((build, descriptor)) = self.0.catalogue.resolve(&row.key) else {
            ui.label("This build is no longer in the catalogue.");
            return None;
        };
        ScrollArea::both().max_height(height - 12.0).show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.strong(format!("{} · {}", row.id, row.version));
                ui.weak(&row.provider);
            });
            if let Some(issue) = &row.issue {
                ui.colored_label(ui.visuals().warn_fg_color, issue);
            }
            ui.label(&row.origin);
            ui.monospace(&build.digest);
            let roots = descriptor
                .commands
                .iter()
                .flat_map(|c| c.spellings())
                .collect::<Vec<_>>();
            ui.label(format!("Commands and aliases   {}", roots.join(", ")));
            let dependencies = &build.manifest.dependencies;
            ui.collapsing(format!("Dependencies ({})", dependencies.len()), |ui| {
                for (name, digest) in dependencies {
                    ui.monospace(format!("{name}   {digest}"));
                }
            });
            ui.collapsing("Full registration", |ui| {
                ui.monospace(format!("{descriptor:#?}"));
            });
        });
        None
    }
}
