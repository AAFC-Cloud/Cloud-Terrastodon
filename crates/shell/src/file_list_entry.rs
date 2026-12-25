use facet::Facet;
use jiff::Timestamp;
use std::path::PathBuf;

/// One filesystem entry returned by `files list`.
#[derive(Debug, Clone, PartialEq, Eq, Facet)]
#[cfg_attr(debug_assertions, facet(deny_unknown_fields))]
pub struct FileListEntry {
    pub path: PathBuf,
    pub name: String,
    pub extension: Option<String>,
    pub size_bytes: u64,
    pub modified: Option<Timestamp>,
    pub is_dir: bool,
}

cloud_terrastodon_registry::register_thing!(FileListEntry);
