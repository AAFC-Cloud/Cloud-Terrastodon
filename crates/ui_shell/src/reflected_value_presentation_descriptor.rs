/// Descriptor for a host- or registry-supplied custom column presentation.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ReflectedValuePresentationDescriptor {
    /// Stable identifier persisted in [`crate::reflected_value_presentation::ReflectedValuePresentation::Custom`].
    pub id: &'static str,
    /// Human-readable label shown in the `Manage columns` format dropdown.
    pub label: &'static str,
}
