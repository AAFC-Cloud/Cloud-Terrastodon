use crate::reflected_object_inspector_column::ReflectedObjectInspectorColumn;
use std::borrow::Cow;

/// Active column sort state for an expanded
/// [`crate::reflected_object_inspector::ReflectedObjectInspector`].
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ReflectedObjectInspectorSort {
    pub column: Option<ReflectedObjectInspectorColumn>,
    pub descending: bool,
}

impl ReflectedObjectInspectorSort {
    /// Cycle a column through ascending (`↑`), descending (`↓`), and source order (none).
    pub fn toggle(&mut self, column: ReflectedObjectInspectorColumn) {
        if self.column != Some(column) {
            self.column = Some(column);
            self.descending = false;
        } else if !self.descending {
            self.descending = true;
        } else {
            self.column = None;
            self.descending = false;
        }
    }

    #[must_use]
    pub const fn indicator(self, column: ReflectedObjectInspectorColumn) -> Option<&'static str> {
        match self.column {
            Some(active) if active as u8 == column as u8 => {
                if self.descending {
                    Some("↓")
                } else {
                    Some("↑")
                }
            }
            _ => None,
        }
    }

    #[must_use]
    pub fn header_label(self, column: ReflectedObjectInspectorColumn) -> Cow<'static, str> {
        match self.indicator(column) {
            Some(arrow) => Cow::Owned(format!("{} {arrow}", column.label())),
            None => Cow::Borrowed(column.label()),
        }
    }
}
