use crate::interactive_scene_fields::SceneFields;
use facet::Facet;
use std::ops::Deref;
use std::ops::DerefMut;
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

impl DerefMut for CanvasRecord {
    fn deref_mut(&mut self) -> &mut Self::Target {
        Arc::make_mut(&mut self.0)
    }
}
