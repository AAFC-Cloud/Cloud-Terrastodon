use blake3::Hash;
use eyre::Context;
use eyre::Report;
use eyre::Result;
use facet::Facet;
use std::fmt;
use std::str::FromStr;

/// BLAKE3 identity of bytes in the local canvas library. Existing scene
/// revisions use 64 hexadecimal digits, without an algorithm tag.
/// Validate at the Facet boundary before a key can name a local file.
#[derive(Clone, Copy, Debug, Eq, Facet, Hash, Ord, PartialEq, PartialOrd)]
#[facet(proxy = String)]
pub struct CanvasAssetDigest([u8; 32]);

impl CanvasAssetDigest {
    pub(super) fn of(bytes: &[u8]) -> Self {
        Self(blake3::hash(bytes).into())
    }
}

impl fmt::Display for CanvasAssetDigest {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        Hash::from(self.0).fmt(f)
    }
}

impl FromStr for CanvasAssetDigest {
    type Err = Report;

    fn from_str(value: &str) -> Result<Self> {
        let hash = Hash::from_hex(value).wrap_err("Invalid canvas asset digest")?;
        Ok(Self(hash.into()))
    }
}

impl TryFrom<String> for CanvasAssetDigest {
    type Error = Report;

    fn try_from(value: String) -> Result<Self> {
        value.parse()
    }
}

impl From<&CanvasAssetDigest> for String {
    fn from(value: &CanvasAssetDigest) -> Self {
        value.to_string()
    }
}

cloud_terrastodon_registry::register_thing!(CanvasAssetDigest);

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wire_keys_are_canonical_filenames_and_invalid_paths_never_decode() -> Result<()> {
        let bytes = b"portable";
        let key = CanvasAssetDigest::of(bytes);
        let hex = blake3::hash(bytes).to_hex().to_string();
        let encoded = facet_json::to_string(&hex.to_ascii_uppercase())?;
        let decoded: CanvasAssetDigest = facet_json::from_str(&encoded)?;
        assert_eq!(decoded, key);
        assert_eq!(facet_json::to_string(&key)?, facet_json::to_string(&hex)?);
        for invalid in [
            "",
            "../../opaque",
            &"z".repeat(64),
            &format!("blake3:{hex}"),
        ] {
            let json = facet_json::to_string(invalid)?;
            assert!(invalid.parse::<CanvasAssetDigest>().is_err());
            assert!(facet_json::from_str::<CanvasAssetDigest>(&json).is_err());
        }
        Ok(())
    }
}
