//! Schema v1 JSON wire representation for persisted physical window placement.

use facet::Facet;

/// Version 1 on-disk representation for [`crate::window_placement::WindowPlacement`].
#[derive(Debug, Facet)]
#[facet(deny_unknown_fields)]
pub(crate) struct WindowPlacementV1 {
    pub(crate) schema_version: u32,
    pub(crate) left: i32,
    pub(crate) top: i32,
    pub(crate) right: i32,
    pub(crate) bottom: i32,
    pub(crate) maximized: bool,
}
