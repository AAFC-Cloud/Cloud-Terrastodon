use crate::ModelBackendInfo;
use facet::Facet;

/// Catalogue of models served by a CTMP model backend provider.
#[derive(Debug, Clone, Default, PartialEq, Eq, Facet)]
#[cfg_attr(debug_assertions, facet(deny_unknown_fields))]
pub struct ModelBackendListResponse {
    pub models: Vec<ModelBackendInfo>,
}
