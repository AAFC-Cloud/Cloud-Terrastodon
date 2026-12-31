use cloud_terrastodon_azure::AzureTenantId;
use eyre::Result;
use eyre::ensure;
use facet::Facet;
use std::fmt;
use std::str::FromStr;

/// The optional tenant component of a portal.azure.com fragment.
#[derive(Debug, Clone, Eq, PartialEq, Hash, Facet)]
#[repr(u8)]
pub enum PortalTenantHint {
    Id(AzureTenantId),
    Domain(String),
}

impl FromStr for PortalTenantHint {
    type Err = eyre::Report;

    fn from_str(value: &str) -> Result<Self> {
        if let Ok(id) = value.parse() {
            return Ok(Self::Id(id));
        }
        ensure!(
            value.contains('.')
                && value.split('.').all(|part| !part.is_empty()
                    && !part.starts_with('-')
                    && !part.ends_with('-')
                    && part.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'-')),
            "Expected a tenant UUID or DNS name"
        );
        Ok(Self::Domain(value.to_ascii_lowercase()))
    }
}

impl fmt::Display for PortalTenantHint {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Id(id) => id.fmt(f),
            Self::Domain(name) => f.write_str(name),
        }
    }
}
