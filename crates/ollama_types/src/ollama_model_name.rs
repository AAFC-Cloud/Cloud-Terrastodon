use arbitrary::Arbitrary;
use arbitrary::Unstructured;
use eyre::Result;
use eyre::ensure;
use facet::Facet;
use std::fmt;
use std::str::FromStr;

/// A name or reference passed as the [Ollama model](https://docs.ollama.com/api/chat#body-model) selector.
///
/// Preserve registry, namespace, tag, digest, and source components for the
/// server to resolve under its own rules.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Facet)]
#[facet(proxy = String)]
pub struct OllamaModelName(String);

impl OllamaModelName {
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl FromStr for OllamaModelName {
    type Err = eyre::Report;

    fn from_str(value: &str) -> Result<Self> {
        Self::try_from(value.to_owned())
    }
}

impl TryFrom<String> for OllamaModelName {
    type Error = eyre::Report;

    fn try_from(value: String) -> Result<Self> {
        ensure!(
            !value.is_empty() && !value.chars().any(|c| c.is_whitespace() || c.is_control()),
            "Ollama model name must be nonempty and contain no whitespace or control characters"
        );
        Ok(Self(value))
    }
}

impl From<&OllamaModelName> for String {
    fn from(value: &OllamaModelName) -> Self {
        value.0.clone()
    }
}

impl fmt::Display for OllamaModelName {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(self.as_str())
    }
}

impl<'a> Arbitrary<'a> for OllamaModelName {
    fn arbitrary(input: &mut Unstructured<'a>) -> arbitrary::Result<Self> {
        Ok(Self(format!("example-model:{}", u16::arbitrary(input)?)))
    }
}

cloud_terrastodon_registry::register_thing!(OllamaModelName);
cloud_terrastodon_registry::register_arbitrary!(OllamaModelName);
