use facet::Facet;

/// Who initiated a command and whose selection rules apply to it.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Hash, Facet)]
#[facet(rename_all = "kebab-case")]
#[repr(u8)]
pub enum ExecutionOrigin {
    User,
    Agent,
}

cloud_terrastodon_registry::register_thing!(ExecutionOrigin);
