use crate::interactive_scene_fields::SceneFields;
use crate::interactive_scene_fields::edited;
use eyre::Result;
use facet::Facet;
use std::ops::Deref;
use std::sync::Arc;

/// An element or file's editable wire fields. Revisions and clipboard
/// selections share untouched records. Editing a field detaches only its
/// record, so an in-flight save and its reader always see a stable value.
/// Both managed and portable JSON retain the original object shape.
#[derive(Clone, Debug, Facet, PartialEq)]
#[facet(transparent)]
pub(super) struct CanvasRecord(Arc<SceneFields>);

impl From<SceneFields> for CanvasRecord {
    fn from(fields: SceneFields) -> Self {
        Self(Arc::new(fields))
    }
}

impl Deref for CanvasRecord {
    type Target = SceneFields;

    fn deref(&self) -> &Self::Target {
        &self.0
    }
}

impl CanvasRecord {
    /// Reuse an encoding only while the two immutable records share storage.
    pub fn shares_fields(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.0, &other.0)
    }

    /// A versioned edit also validates element metadata. Replace the
    /// record only when the change succeeds and actually changes a field.
    pub fn edit(&mut self, change: impl FnOnce(&mut SceneFields) -> Result<()>) -> Result<()> {
        if let Some(updated) = edited(self, change)? {
            *self = updated.into();
        }
        Ok(())
    }

    /// Detach only when replacing an unversioned field, for example
    /// assigning fresh IDs to a clipboard selection or an image file.
    pub fn make_mut(&mut self) -> &mut SceneFields {
        Arc::make_mut(&mut self.0)
    }
}
