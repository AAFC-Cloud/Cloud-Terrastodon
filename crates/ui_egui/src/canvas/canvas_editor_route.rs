use super::canvas_crop_mode::CanvasCropMode;
use super::canvas_editor::CanvasEditor;
use eyre::Result;
use eyre::ensure;

/// Open an editor control once the requested drawing has loaded. The
/// query and transient mode stay out of persisted tab addresses.
#[derive(Debug, PartialEq, Eq)]
pub(super) enum CanvasEditorRoute {
    Find(String),
    Crop,
}

impl CanvasEditorRoute {
    pub fn parse(section: &str) -> Result<Option<Self>> {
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
            editor.can_start_input(),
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
            Self::Find(query) => {
                editor.crop = None;
                editor.find.restore(query);
                editor.find.activate();
            }
            Self::Crop => {
                ensure!(editor.start_crop(), "Image no longer available to crop");
            }
        }
        Ok(())
    }
}
