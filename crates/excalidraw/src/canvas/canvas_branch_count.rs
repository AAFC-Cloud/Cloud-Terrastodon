use eyre::Report;
use eyre::Result;
use eyre::ensure;
use eyre::eyre;
use facet::Facet;

/// Number of children in a single [Excalidraw flowchart gesture](https://github.com/excalidraw/excalidraw/blob/82d5847e5/packages/element/src/flowchart.ts#L626-L656).
/// Omitting the count creates one child. An empty branch is never an edit.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Facet)]
#[facet(proxy = u16)]
pub struct CanvasBranchCount(u16);

impl CanvasBranchCount {
    pub fn get(self) -> u16 {
        self.0
    }

    pub fn increment(self) -> Result<Self> {
        self.0
            .checked_add(1)
            .map(Self)
            .ok_or_else(|| eyre!("This branch already has {} children", self.0))
    }
}

impl Default for CanvasBranchCount {
    fn default() -> Self {
        Self(1)
    }
}

impl TryFrom<u16> for CanvasBranchCount {
    type Error = Report;
    fn try_from(value: u16) -> Result<Self> {
        ensure!(value > 0, "A branch needs at least one child");
        Ok(Self(value))
    }
}

impl From<&CanvasBranchCount> for u16 {
    fn from(value: &CanvasBranchCount) -> Self {
        value.get()
    }
}

cloud_terrastodon_registry::register_thing!(CanvasBranchCount);
