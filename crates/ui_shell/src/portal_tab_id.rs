/// A tab's identity across drag-and-drop, reordering, and selection changes.
#[derive(Clone, Copy, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
pub struct PortalTabId(pub u64);
