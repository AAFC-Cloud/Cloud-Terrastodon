use facet::Facet;
use std::path::PathBuf;
/// A configured location grants no file access.
#[derive(Debug, Facet)]
#[cfg_attr(debug_assertions, facet(deny_unknown_fields))]
pub struct RepoLocationRecord {
    pub name: String,
    pub path: PathBuf,
}
cloud_terrastodon_registry::register_thing!(RepoLocationRecord);
