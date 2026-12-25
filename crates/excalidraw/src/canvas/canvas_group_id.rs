use crate::interactive_scene_fields::SceneFields;
use crate::interactive_scene_fields::non_null;
use eyre::Context;
use eyre::Report;
use eyre::Result;
use eyre::ensure;
use facet::Facet;
use uuid::Uuid;

/// A scene-local group identity. Excalidraw lists the innermost group
/// first and appends an enclosing group at the end of each member's
/// [groupIds](https://github.com/excalidraw/excalidraw/blob/82d5847e5/packages/element/src/groups.ts).
#[derive(Debug, Clone, PartialEq, Eq, Hash, Facet)]
#[facet(proxy = String)]
pub struct CanvasGroupId(String);

impl TryFrom<String> for CanvasGroupId {
    type Error = Report;

    fn try_from(value: String) -> Result<Self> {
        // The value is opaque. Trimming a nonblank ID could merge two
        // unrelated groups from an imported scene.
        ensure!(!value.trim().is_empty(), "Missing Excalidraw group ID");
        Ok(Self(value))
    }
}

impl From<&CanvasGroupId> for String {
    fn from(id: &CanvasGroupId) -> Self {
        id.0.clone()
    }
}

impl CanvasGroupId {
    pub(super) fn fresh() -> Self {
        Self(Uuid::new_v4().simple().to_string())
    }

    pub(super) fn read(fields: &SceneFields) -> Result<Vec<Self>> {
        match non_null(fields, "groupIds") {
            None | Some("[]") => Ok(Vec::new()),
            Some(raw) => facet_json::from_str(raw).wrap_err("Reading Excalidraw group IDs"),
        }
    }
}

cloud_terrastodon_registry::register_thing!(CanvasGroupId);
