use super::CanvasCardPresentation;
use super::CanvasResourceAddress;
use crate::interactive_scene_fields::SceneFields;
use facet::Facet;

/// These fields are flattened into the CLI inspection format.
/// File and URL targets remain plain strings. Only a verified text element
/// may expose its address as an editable CT reference.
#[derive(Clone, Debug, Default, Eq, Facet, PartialEq)]
#[facet(invariants = CanvasReference::consistent)]
pub struct CanvasReference {
    reference: Option<String>,
    #[facet(default)]
    is_resource_reference: bool,
    #[facet(default)]
    pub card_presentation: Option<CanvasCardPresentation>,
}

impl CanvasReference {
    pub(super) fn read(
        reference: Option<String>,
        custom: &SceneFields,
        fields: &SceneFields,
        candidate: Option<&str>,
    ) -> Self {
        let is_resource_reference =
            reference
                .as_deref()
                .zip(candidate)
                .is_some_and(|(address, display)| {
                    CanvasResourceAddress::matches_text(address, custom, fields, display)
                });
        Self {
            reference,
            is_resource_reference,
            card_presentation: custom
                .get("ctCard")
                .filter(|_| is_resource_reference)
                .and_then(|data| facet_json::from_str(data.as_str()).ok()),
        }
    }

    fn consistent(&self) -> bool {
        !self.is_resource_reference || self.as_deref().is_some_and(CanvasResourceAddress::valid)
    }

    pub fn as_deref(&self) -> Option<&str> {
        self.reference.as_deref()
    }

    pub fn resource_address(&self) -> Option<&str> {
        self.as_deref().filter(|_| self.is_resource_reference)
    }
}

cloud_terrastodon_registry::register_thing!(CanvasReference);
