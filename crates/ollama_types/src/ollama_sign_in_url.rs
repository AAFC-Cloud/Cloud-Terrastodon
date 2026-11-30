use arbitrary::Arbitrary;
use arbitrary::Unstructured;
use eyre::Result;
use eyre::WrapErr;
use facet::Facet;
use std::fmt;
use std::str::FromStr;
use url::Url;

/// The sign-in URL an [Ollama API error](https://github.com/ollama/ollama/blob/d0e848237/api/client.go) may report.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Facet)]
#[facet(proxy = String)]
pub struct OllamaSignInUrl(Url);

impl OllamaSignInUrl {
    pub fn as_url(&self) -> &Url {
        &self.0
    }
}

impl FromStr for OllamaSignInUrl {
    type Err = eyre::Report;

    fn from_str(value: &str) -> Result<Self> {
        Ok(Self(Url::parse(value).wrap_err("parsing the Ollama URL")?))
    }
}

impl TryFrom<String> for OllamaSignInUrl {
    type Error = eyre::Report;

    fn try_from(value: String) -> Result<Self> {
        value.parse()
    }
}

impl From<&OllamaSignInUrl> for String {
    fn from(value: &OllamaSignInUrl) -> Self {
        value.0.as_str().to_owned()
    }
}

impl fmt::Display for OllamaSignInUrl {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(self.0.as_str())
    }
}

impl<'a> Arbitrary<'a> for OllamaSignInUrl {
    fn arbitrary(input: &mut Unstructured<'a>) -> arbitrary::Result<Self> {
        format!(
            "https://ollama.example.invalid/sign-in/{}",
            u16::arbitrary(input)?
        )
        .parse()
        .map_err(|_| arbitrary::Error::IncorrectFormat)
    }
}

cloud_terrastodon_registry::register_thing!(OllamaSignInUrl);
cloud_terrastodon_registry::register_arbitrary!(OllamaSignInUrl);
