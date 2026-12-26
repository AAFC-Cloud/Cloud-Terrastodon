use super::canvas_crop_mode::CanvasCropMode;
use super::canvas_editor::CanvasEditor;
use super::canvas_view::CanvasView;
use cloud_terrastodon_excalidraw::CanvasExportRegion;
use cloud_terrastodon_excalidraw::CanvasFormat;
use eyre::Result;
use eyre::ensure;
use eyre::eyre;

/// Open a drawing control once its document has loaded. The
/// query and transient mode stay out of persisted tab addresses.
#[derive(Debug, PartialEq, Eq)]
pub(super) enum CanvasEditorRoute {
    Find(String),
    Zen(bool),
    Crop,
    Export(CanvasFormat, Option<CanvasExportRegion>),
}

impl CanvasEditorRoute {
    pub fn view(&self) -> CanvasView {
        match self {
            Self::Find(_) | Self::Crop | Self::Zen(_) => CanvasView::Editor,
            Self::Export(..) => CanvasView::Export,
        }
    }

    pub fn parse(section: &str) -> Result<Option<Self>> {
        if let Some(suffix) = section.strip_prefix("export/") {
            let (extension, area) = match suffix.split_once('/') {
                Some((extension, area)) => (extension, Some(area)),
                None => (suffix, None),
            };
            let format = CanvasFormat::from_extension(extension).ok_or_else(|| {
                let choices = CanvasFormat::ALL
                    .map(|f| format!("export/{}", f.extension()))
                    .join(", ");
                eyre!("Choose one of {choices}")
            })?;
            ensure!(
                area.is_none() || matches!(format, CanvasFormat::Png | CanvasFormat::Svg),
                "Choose PNG or SVG to export part of a drawing"
            );
            let region = area.map(CanvasExportRegion::parse).transpose()?;
            return Ok(Some(Self::Export(format, region)));
        }
        if matches!(section, "zen" | "zen/off") {
            return Ok(Some(Self::Zen(section == "zen")));
        }
        if section == "crop" {
            return Ok(Some(Self::Crop));
        }
        if let ("find", query) = section.split_once('/').unwrap_or((section, "")) {
            ensure!(
                !query
                    .chars()
                    .any(|c| c.is_control() || matches!(c, '\u{2028}' | '\u{2029}')),
                "Use a single line for a canvas search"
            );
            return Ok(Some(Self::Find(query.trim().to_owned())));
        }
        Ok(None)
    }

    pub fn check(&self, editor: &CanvasEditor) -> Result<()> {
        ensure!(
            editor.conflict.is_none(),
            "Resolve the canvas save conflict first"
        );
        ensure!(
            if matches!(self, Self::Zen(_)) {
                editor.can_change_layout()
            } else {
                editor.can_start_input()
            },
            "Finish the current canvas action first"
        );
        if *self == Self::Crop {
            ensure!(
                !editor.busy,
                "Wait for the pending canvas operation before cropping"
            );
            ensure!(
                CanvasCropMode::target(&editor.doc).is_some(),
                "Select one embedded raster image before entering crop mode"
            );
        }
        Ok(())
    }

    pub fn open(self, editor: &mut CanvasEditor) -> Result<()> {
        self.check(editor)?;
        match self {
            Self::Zen(enabled) => editor.set_zen(enabled),
            Self::Find(query) => {
                editor.crop = None;
                editor.find.restore(query);
                editor.find.activate();
            }
            Self::Export(format, region) => {
                editor.timeline.return_to_head();
                editor.export.choose_format(format);
                if let Some(region) = region {
                    editor.export.choose_region(region);
                }
            }
            Self::Crop => {
                ensure!(editor.start_crop(), "Image no longer available to crop");
            }
        }
        Ok(())
    }
}
