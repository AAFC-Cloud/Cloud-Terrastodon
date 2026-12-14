use arbitrary::Arbitrary;
use arbitrary::Unstructured;
use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use eyre::Result;
use eyre::WrapErr;
use eyre::ensure;
use facet::Facet;
use std::fmt;

/// Image data for an [Ollama vision request](https://docs.ollama.com/capabilities/vision).
///
/// Ollama's REST API represents image bytes as a base64 string. The server
/// owns image-format support and decoding.
#[derive(Clone, PartialEq, Eq, Facet)]
#[facet(proxy = String)]
pub struct OllamaImage(#[facet(sensitive)] String);

impl OllamaImage {
    pub fn bytes(&self) -> Result<Vec<u8>> {
        STANDARD
            .decode(&self.0)
            .wrap_err("decoding Ollama attachment")
    }
    pub fn from_bytes(bytes: &[u8]) -> Result<Self> {
        ensure!(!bytes.is_empty(), "Ollama image has no data");
        Ok(Self(STANDARD.encode(bytes)))
    }
}

impl TryFrom<String> for OllamaImage {
    type Error = eyre::Report;

    fn try_from(value: String) -> Result<Self> {
        ensure!(!value.is_empty(), "Ollama image has no data");
        STANDARD
            .decode(&value)
            .wrap_err("decoding Ollama image base64")?;
        Ok(Self(value))
    }
}

impl From<&OllamaImage> for String {
    fn from(value: &OllamaImage) -> Self {
        value.0.clone()
    }
}

impl fmt::Debug for OllamaImage {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("OllamaImage")
            .finish_non_exhaustive()
    }
}

impl<'a> Arbitrary<'a> for OllamaImage {
    fn arbitrary(input: &mut Unstructured<'a>) -> arbitrary::Result<Self> {
        // A 1×1 GIF with a valid image header and no external data.
        let mut bytes = *b"GIF89a\x01\x00\x01\x00\x80\x00\x00\x00\x00\x00\xff\xff\xff!\xf9\x04\x01\x00\x00\x00\x00,\x00\x00\x00\x00\x01\x00\x01\x00\x00\x02\x02D\x01\x00;";
        bytes[13] = u8::arbitrary(input)?;
        Self::from_bytes(&bytes).map_err(|_| arbitrary::Error::IncorrectFormat)
    }
}

cloud_terrastodon_registry::register_thing!(OllamaImage);
cloud_terrastodon_registry::register_arbitrary!(OllamaImage);
