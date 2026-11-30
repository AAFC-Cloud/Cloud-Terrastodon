use arbitrary::Arbitrary;
use arbitrary::Unstructured;
use eyre::Result;
use eyre::WrapErr;
use facet::Facet;
use std::fmt;
use std::str::FromStr;
use url::Url;

/// The upstream server URL reported by [Ollama](https://github.com/ollama/ollama/blob/d0e848237/api/types.go) for a remote model.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Facet)]
#[facet(proxy = String)]
pub struct OllamaRemoteHostUrl(Url);

impl OllamaRemoteHostUrl {
    pub fn as_url(&self) -> &Url {
        &self.0
    }
}

impl FromStr for OllamaRemoteHostUrl {
    type Err = eyre::Report;

    fn from_str(value: &str) -> Result<Self> {
        Ok(Self(Url::parse(value).wrap_err("parsing the Ollama URL")?))
    }
}

impl TryFrom<String> for OllamaRemoteHostUrl {
    type Error = eyre::Report;

    fn try_from(value: String) -> Result<Self> {
        value.parse()
    }
}

impl From<&OllamaRemoteHostUrl> for String {
    fn from(value: &OllamaRemoteHostUrl) -> Self {
        value.0.as_str().to_owned()
    }
}

impl fmt::Display for OllamaRemoteHostUrl {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(self.0.as_str())
    }
}

impl<'a> Arbitrary<'a> for OllamaRemoteHostUrl {
    fn arbitrary(input: &mut Unstructured<'a>) -> arbitrary::Result<Self> {
        format!(
            "https://ollama.example.invalid/upstream/{}",
            u16::arbitrary(input)?
        )
        .parse()
        .map_err(|_| arbitrary::Error::IncorrectFormat)
    }
}

cloud_terrastodon_registry::register_thing!(OllamaRemoteHostUrl);
cloud_terrastodon_registry::register_arbitrary!(OllamaRemoteHostUrl);
