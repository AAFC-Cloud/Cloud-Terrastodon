use facet::Facet;

/// Whether evaluation may continue after denying an invocation.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Facet)]
#[facet(rename_all = "kebab-case")]
#[repr(u8)]
pub enum DenyContinuationMode {
    #[default]
    Continue,
    Stop,
}

cloud_terrastodon_registry::register_thing!(DenyContinuationMode);
