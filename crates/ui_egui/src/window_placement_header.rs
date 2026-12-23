//! Version header probed before decoding persisted physical window placement.

use facet::Facet;

/// Minimal header used to validate `schema_version` before applying strict
/// field checks on a concrete placement schema record.
#[derive(Debug, Facet)]
pub(crate) struct WindowPlacementHeader {
    #[facet(default)]
    pub(crate) schema_version: Option<u32>,
}
