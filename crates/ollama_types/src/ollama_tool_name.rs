use arbitrary::Arbitrary;
use arbitrary::Unstructured;
use eyre::Result;
use eyre::ensure;
use facet::Facet;
use std::fmt;
use std::str::FromStr;

/// A function name used in [Ollama tool definitions and calls](https://docs.ollama.com/capabilities/tool-calling).
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Facet)]
#[facet(proxy = String)]
pub struct OllamaToolName(String);

impl OllamaToolName {
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl FromStr for OllamaToolName {
    type Err = eyre::Report;

    fn from_str(value: &str) -> Result<Self> {
        Self::try_from(value.to_owned())
    }
}

impl TryFrom<String> for OllamaToolName {
    type Error = eyre::Report;

    fn try_from(value: String) -> Result<Self> {
        ensure!(
            !value.is_empty() && !value.chars().any(|c| c.is_whitespace() || c.is_control()),
            "Ollama tool name must be nonempty and contain no whitespace or control characters"
        );
        Ok(Self(value))
    }
}

impl From<&OllamaToolName> for String {
    fn from(value: &OllamaToolName) -> Self {
        value.0.clone()
    }
}

impl fmt::Display for OllamaToolName {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(self.as_str())
    }
}

impl<'a> Arbitrary<'a> for OllamaToolName {
    fn arbitrary(input: &mut Unstructured<'a>) -> arbitrary::Result<Self> {
        Ok(Self(format!("example_tool_{}", u16::arbitrary(input)?)))
    }
}

cloud_terrastodon_registry::register_thing!(OllamaToolName);
cloud_terrastodon_registry::register_arbitrary!(OllamaToolName);
