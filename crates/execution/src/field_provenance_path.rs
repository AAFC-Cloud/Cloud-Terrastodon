use facet::Facet;
/// Private storage keeps every segment nonempty, including on wire input.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Facet)]
#[facet(proxy=String)]
pub struct FieldProvenancePath(String);
impl FieldProvenancePath {
    pub fn new(path: impl Into<String>) -> eyre::Result<Self> {
        path.into().try_into()
    }
    pub fn parse(path: &str) -> eyre::Result<Self> {
        Self::new(path)
    }
    pub fn as_str(&self) -> &str {
        &self.0
    }
    pub fn segments(&self) -> impl Iterator<Item = &str> {
        self.0.split('.')
    }
    /// Strict prefixes from root to immediate parent.
    pub fn ancestors(&self) -> impl Iterator<Item = Self> + '_ {
        self.0
            .match_indices('.')
            .map(|(i, _)| Self(self.0[..i].to_owned()))
    }
}
impl TryFrom<String> for FieldProvenancePath {
    type Error = eyre::Report;
    fn try_from(path: String) -> eyre::Result<Self> {
        eyre::ensure!(
            !path.split('.').any(str::is_empty),
            "empty provenance segment"
        );
        Ok(Self(path))
    }
}
impl From<&FieldProvenancePath> for String {
    fn from(path: &FieldProvenancePath) -> Self {
        path.0.clone()
    }
}
impl std::borrow::Borrow<str> for FieldProvenancePath {
    fn borrow(&self) -> &str {
        self.as_str()
    }
}
cloud_terrastodon_registry::register_thing!(FieldProvenancePath);
