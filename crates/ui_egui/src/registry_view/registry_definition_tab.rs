/// The facet of a type being inspected in one Registry pane.
#[derive(Clone, Copy, Default, PartialEq, Eq)]
pub(super) enum RegistryDefinitionTab {
    #[default]
    Members,
    Functions,
    Contracts,
    References,
}
