use super::CanvasFormat;
use facet::Facet;
use std::path::PathBuf;

/// A validated drawing found under a configured discovery root.
#[derive(Clone, Debug, Facet, PartialEq)]
pub struct CanvasFile {
    pub path: PathBuf,
    pub format: CanvasFormat,
    pub elements: usize,
}

cloud_terrastodon_registry::register_thing!(CanvasFile);
