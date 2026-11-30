use arbitrary::Arbitrary;
use arbitrary::Unstructured;
use eyre::Result;
use eyre::WrapErr;
use eyre::ensure;
use eyre::eyre;
use facet::Facet;
use std::fmt;
use std::str::FromStr;
use url::Host;
use url::Url;

/// A loopback origin serving the [Ollama API](https://docs.ollama.com/api/introduction).
///
/// Cloud Terrastodon accepts HTTP and HTTPS loopback origins with optional ports.
/// The origin is stored without credentials, a route, a query, or a fragment.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Facet)]
#[facet(proxy = String)]
pub struct OllamaServerUrl(Url);

impl OllamaServerUrl {
    /// Use Ollama's default local listen address.
    pub fn local() -> Result<Self> {
        "http://127.0.0.1:11434".parse()
    }

    pub fn as_url(&self) -> &Url {
        &self.0
    }
}

impl FromStr for OllamaServerUrl {
    type Err = eyre::Report;

    fn from_str(value: &str) -> Result<Self> {
        Self::try_from(Url::parse(value).wrap_err("parsing the Ollama server URL")?)
    }
}

impl TryFrom<Url> for OllamaServerUrl {
    type Error = eyre::Report;

    fn try_from(mut url: Url) -> Result<Self> {
        ensure!(
            matches!(url.scheme(), "http" | "https")
                && url.path() == "/"
                && url.username().is_empty()
                && url.password().is_none()
                && url.query().is_none()
                && url.fragment().is_none(),
            "Ollama server URL must be a loopback HTTP or HTTPS origin"
        );
        // Keep HTTPS hostnames intact for certificate identity verification.
        match url.host() {
            Some(Host::Ipv4(address)) if address.is_loopback() => {}
            Some(Host::Ipv6(address)) if address.is_loopback() => {}
            Some(Host::Domain("localhost")) => {
                if url.scheme() == "http" {
                    url.set_host(Some("127.0.0.1"))?;
                }
            }
            _ => return Err(eyre!("Ollama server URL must use a loopback host")),
        }
        Ok(Self(url))
    }
}

impl TryFrom<String> for OllamaServerUrl {
    type Error = eyre::Report;

    fn try_from(value: String) -> Result<Self> {
        value.parse()
    }
}

impl From<&OllamaServerUrl> for String {
    fn from(value: &OllamaServerUrl) -> Self {
        value.0.as_str().to_owned()
    }
}

impl fmt::Display for OllamaServerUrl {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(self.0.as_str())
    }
}

impl<'a> Arbitrary<'a> for OllamaServerUrl {
    fn arbitrary(input: &mut Unstructured<'a>) -> arbitrary::Result<Self> {
        let port = input.int_in_range(1u16..=u16::MAX)?;
        format!("http://127.0.0.1:{port}")
            .parse()
            .map_err(|_| arbitrary::Error::IncorrectFormat)
    }
}

cloud_terrastodon_registry::register_thing!(OllamaServerUrl);
cloud_terrastodon_registry::register_arbitrary!(OllamaServerUrl);

#[cfg(test)]
mod tests {
    use super::OllamaServerUrl;

    #[test]
    fn endpoint_validation_preserves_local_ports_and_ipv6() -> eyre::Result<()> {
        assert_eq!(
            "http://localhost:11434".parse::<OllamaServerUrl>()?,
            OllamaServerUrl::local()?
        );
        let ipv6: OllamaServerUrl = "http://[::1]:4444/".parse()?;
        assert_eq!(ipv6.as_url().port(), Some(4444));
        for endpoint in [
            "http://localhost.example",
            "http://192.168.0.1:11434",
            "http://localhost:11434/api/chat",
            "http://localhost:11434/?token=a",
            "http://user@example.net@127.0.0.1",
            "file:///tmp/ollama",
        ] {
            assert!(endpoint.parse::<OllamaServerUrl>().is_err(), "{endpoint}");
        }
        Ok(())
    }

    #[test]
    fn facet_decoding_enforces_the_same_loopback_policy() -> eyre::Result<()> {
        let loopback = facet_json::to_string("http://[::1]:4444")?;
        let address: OllamaServerUrl = facet_json::from_str(&loopback)?;
        assert_eq!(address.as_url().port(), Some(4444));
        let nonlocal = facet_json::to_string("https://www.example.com")?;
        assert!(facet_json::from_str::<OllamaServerUrl>(&nonlocal).is_err());
        Ok(())
    }
}
