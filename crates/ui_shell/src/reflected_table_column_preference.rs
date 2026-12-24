use crate::reflected_value_presentation::ReflectedValuePresentation;
use facet::Facet;

/// Persisted visibility and presentation choice for a single reflected table column.
#[derive(Clone, Debug, PartialEq, Eq, Facet)]
pub struct ReflectedTableColumnPreference {
    pub key: String,
    pub visible: bool,
    #[facet(default)]
    pub presentation: ReflectedValuePresentation,
}
