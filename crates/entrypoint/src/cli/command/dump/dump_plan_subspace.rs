use cloud_terrastodon_registry::ActionSubspace;
use facet::Facet;

/// Action subspaces for `ct dump plan`, separating pure offline request-graph
/// planning from invocations that write an Excalidraw diagram to `--diagram`.
#[derive(Facet, Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum DumpPlanSubspace {
    /// Compute the offline request plan without writing any files. Omit
    /// `--diagram` to stay in this read-only subspace.
    PlanOnly,
    /// Compute the offline request plan and write an editable Excalidraw
    /// diagram to `--diagram`.
    WriteDiagram,
}

impl ActionSubspace for DumpPlanSubspace {}
