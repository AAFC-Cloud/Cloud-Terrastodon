use facet::Facet;

/// Presentation arguments in an operation page address. These never become
/// provider arguments and cannot change which service or account is queried.
#[derive(Default, Clone, PartialEq, Eq, Debug, Facet)]
#[cfg_attr(debug_assertions, facet(deny_unknown_fields))]
pub struct TablePresentation {
    #[facet(figue::named, default)]
    pub search: String,
    #[facet(figue::named, default)]
    pub filter: String,
    #[facet(figue::named, default)]
    pub group: String,
    #[facet(figue::named, default)]
    pub sort: String,
    #[facet(figue::named, default)]
    pub descending: bool,
    #[facet(figue::named, default)]
    pub reveal: String,
}

cloud_terrastodon_registry::register_thing!(TablePresentation);
