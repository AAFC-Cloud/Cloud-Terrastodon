use crate::WindowEventKind;
use facet::Facet;

/// One retained window change. `sequence` is a monotonic cursor within the
/// lifetime of the window process.
#[derive(Debug, Clone, Eq, PartialEq, Facet)]
pub struct WindowEvent {
    pub sequence: u64,
    pub kind: WindowEventKind,
}
