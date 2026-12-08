/// One reflected unit variant of an [`crate::ActionSubspace`] enum.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ActionSubspaceVariant<S> {
    pub value: S,
    pub index: usize,
    pub name: &'static str,
    pub doc: &'static [&'static str],
}
