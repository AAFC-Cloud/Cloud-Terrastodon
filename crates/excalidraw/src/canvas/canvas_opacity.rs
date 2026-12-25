use super::CanvasDocument;
use eyre::Report;
use eyre::Result;
use eyre::ensure;
use facet::Facet;
use std::collections::HashSet;

/// An opacity edit in Excalidraw percentage points. Imported elements
/// keep their original numeric representation until explicitly restyled.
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
    /// The style menu needs a value only if all selected owners agree.
    pub fn selected_opacity(&self) -> Option<CanvasOpacity> {
        let selected = self.selection.iter().collect::<HashSet<_>>();
        let mut values = self
            .drawing()
            .elements
            .iter()
            .filter(|item| selected.contains(&item.id))
            .map(|item| item.opacity);
        let first = values.next()?;
        values
            .all(|v| v == first)
            .then(|| CanvasOpacity((first * 100.).round() as u8))
    }
}

cloud_terrastodon_registry::register_thing!(CanvasOpacity);

#[cfg(test)]
mod tests {
    use super::*;
    use crate::CanvasAction;

    #[test]
    fn opacity_is_checked_before_an_action_can_enter_the_queue() -> Result<()> {
        for bad in [101, 255] {
            assert!(CanvasOpacity::try_from(bad).is_err());
        }
        let edit = CanvasAction::Style {
            opacity: Some(CanvasOpacity::try_from(43)?),
            fill: None,
            stroke: None,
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
