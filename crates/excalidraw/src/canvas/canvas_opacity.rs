use super::CanvasDocument;
use eyre::Report;
use eyre::Result;
use eyre::ensure;
use facet::Facet;
use std::collections::HashSet;

/// An edit in whole [Excalidraw opacity](https://github.com/excalidraw/excalidraw/blob/82d5847e5/packages/element/src/types.ts#L51)
/// percentage points. Imported values may contain fractional percentages.
#[derive(Clone, Copy, Debug, Eq, Facet, PartialEq)]
#[facet(proxy = u8)]
pub struct CanvasOpacity(u8);

impl CanvasOpacity {
    pub fn percent(self) -> u8 {
        self.0
    }

    pub fn tenths() -> [Self; 11] {
        [0, 10, 20, 30, 40, 50, 60, 70, 80, 90, 100].map(Self)
    }
}

impl TryFrom<u8> for CanvasOpacity {
    type Error = Report;

    fn try_from(value: u8) -> Result<Self> {
        ensure!(value <= 100, "Opacity must be between 0 and 100 percent");
        Ok(Self(value))
    }
}

impl From<&CanvasOpacity> for u8 {
    fn from(value: &CanvasOpacity) -> Self {
        value.percent()
    }
}

impl CanvasDocument {
    /// Shared rendered opacity in 0..=1, including fractional source
    /// percentages. Return no value for an empty or mixed selection.
    pub fn selected_opacity(&self) -> Option<f64> {
        let selected = self.selection.iter().collect::<HashSet<_>>();
        let mut values = self
            .drawing()
            .elements
            .iter()
            .filter(|item| selected.contains(&item.id))
            .map(|item| item.opacity);
        let first = values.next()?;
        values.all(|v| v == first).then_some(first)
    }
}

cloud_terrastodon_registry::register_thing!(CanvasOpacity);

#[cfg(test)]
mod tests {
    use super::*;
    use crate::CanvasAction;

    #[test]
    fn selection_reports_fractional_and_clamped_source_values_without_rewriting() -> Result<()> {
        use crate::CanvasElementKind;
        use crate::CanvasRect;
        use crate::CanvasScene;
        use crate::interactive_scene_fields::set;

        let doc = CanvasDocument::open(CanvasScene::blank()?)?.apply(&[CanvasAction::Shape {
            kind: CanvasElementKind::Rectangle,
            bounds: CanvasRect::between([0., 0.], [100., 80.]),
        }])?;
        for (percent, rendered) in [(42.5, 0.425), (150., 1.), (-20., 0.)] {
            let mut scene = doc.scene().clone();
            set(scene.elements[0].make_mut(), "opacity", &percent)?;
            let imported = CanvasDocument::open(scene.clone())?;
            assert_eq!(imported.selected_opacity(), None);
            let selected = imported.apply(&[CanvasAction::SelectAll])?;
            assert_eq!(selected.selected_opacity(), Some(rendered));
            assert_eq!(selected.scene(), &scene);
        }
        Ok(())
    }

    #[test]
    fn opacity_is_checked_before_an_action_can_enter_the_queue() -> Result<()> {
        for bad in [101, 255] {
            assert!(CanvasOpacity::try_from(bad).is_err());
        }
        let edit = CanvasAction::Style {
            opacity: Some(CanvasOpacity::try_from(43)?),
            fill: None,
            stroke: None,
            pattern: None,
            rounded: None,
            weight: None,
        };
        let text = facet_json::to_string(&edit)?;
        assert!(text.contains("\"opacity\":43"));
        assert_eq!(facet_json::from_str::<CanvasAction>(&text)?, edit);
        for invalid in ["101", "-1", "0.5", "256"] {
            assert!(facet_json::from_str::<CanvasAction>(&text.replace("43", invalid)).is_err());
        }
        Ok(())
    }
}
