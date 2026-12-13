use facet::Facet;

/// An operation page contributed by this command. The host constructs
/// the route from the command path and quotes each argument separately.
#[derive(Clone, Debug, Eq, PartialEq, Facet)]
pub struct Navigation {
    pub id: String,
    pub label: String,
    pub icon: String,
    #[facet(default)]
    pub arguments: Vec<String>,
}
