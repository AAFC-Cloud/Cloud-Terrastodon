use facet::Facet;

/// Reviewer instruction for sharing the resulting output.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Facet)]
#[facet(rename_all = "kebab-case")]
#[repr(u8)]
pub enum OutputDisclosureChoice {
    ShareAutomatically,
    #[default]
    ReviewOutputFirst,
    KeepHiddenFromModel,
}

cloud_terrastodon_registry::register_thing!(OutputDisclosureChoice);
