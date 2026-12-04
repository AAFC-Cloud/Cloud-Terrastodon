use arbitrary::Arbitrary;
use arbitrary::Unstructured;
use facet::Facet;
use std::fmt;
use url::Url;

/// A [redirect URI registered with Microsoft Entra](https://learn.microsoft.com/en-us/entra/identity-platform/reply-url).
/// Retains the configured spelling because redirect URI matching can depend on it.
#[derive(Debug, Clone, PartialEq, Eq, Facet)]
#[facet(proxy = String)]
pub struct EntraApplicationRedirectUri(String);

impl TryFrom<String> for EntraApplicationRedirectUri {
    type Error = url::ParseError;

    fn try_from(value: String) -> Result<Self, Self::Error> {
        Url::parse(&value)?;
        Ok(Self(value))
    }
}

impl From<&EntraApplicationRedirectUri> for String {
    fn from(value: &EntraApplicationRedirectUri) -> Self {
        value.0.clone()
    }
}

impl fmt::Display for EntraApplicationRedirectUri {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.0)
    }
}

impl<'a> Arbitrary<'a> for EntraApplicationRedirectUri {
    fn arbitrary(input: &mut Unstructured<'a>) -> arbitrary::Result<Self> {
        Self::try_from(format!(
            "https://application.invalid/callback/{}",
            u64::arbitrary(input)?
        ))
        .map_err(|_| arbitrary::Error::IncorrectFormat)
    }
}

cloud_terrastodon_registry::register_thing!(EntraApplicationRedirectUri);
cloud_terrastodon_registry::register_arbitrary!(EntraApplicationRedirectUri);

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn redirect_uri_keeps_its_configured_case_and_escaping() -> eyre::Result<()> {
        let wire = r#""msauth.Example.App://auth/a%2fb""#;
        let redirect_uri: EntraApplicationRedirectUri = facet_json::from_str(wire)?;
        assert_eq!(redirect_uri.to_string(), "msauth.Example.App://auth/a%2fb");
        assert_eq!(facet_json::to_string(&redirect_uri)?, wire);
        Ok(())
    }
}
