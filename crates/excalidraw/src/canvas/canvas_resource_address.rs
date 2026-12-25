use crate::interactive_scene_fields::SceneFields;
use crate::interactive_scene_fields::json_token;
use crate::interactive_scene_fields::non_null;
use crate::interactive_scene_fields::string;
use crate::interactive_scene_fields::token;
use eyre::Report;
use eyre::Result;
use eyre::ensure;
use facet::Facet;
use std::str::FromStr;

// Facet's String proxy also accepts JSON numbers. Inspect the original
// action token before deserializing the otherwise untyped omnibar text.
#[allow(
    clippy::disallowed_types,
    reason = "The canvas action transport must distinguish numeric-looking addresses from JSON numbers before coercion."
)]
type AddressToken = facet_json::RawJson<'static>;

/// A single line copied from the omnibar. This is opaque display text.
/// In particular, validation never parses, executes or resolves the address.
#[derive(Clone, Debug, Eq, Facet, PartialEq)]
#[facet(proxy = AddressToken)]
pub struct CanvasResourceAddress(String);

impl CanvasResourceAddress {
    pub fn as_str(&self) -> &str {
        &self.0
    }

    pub const REQUIREMENTS: &str = "Supply a nonempty single-line CT address without surrounding whitespace or control characters";

    /// A pasted address can have surrounding typographic spaces. Do not
    /// strip line endings or controls, and preserve all interior spacing.
    pub fn input(value: &str) -> &str {
        value.trim_matches(|c: char| {
            c.is_whitespace() && !c.is_control() && !matches!(c, '\u{2028}' | '\u{2029}')
        })
    }

    pub fn valid(value: &str) -> bool {
        !value.is_empty()
            && value.trim() == value
            && !value.contains(|c: char| c.is_control() || matches!(c, '\u{2028}' | '\u{2029}'))
    }

    /// Another editor may have changed either the visible text or its
    /// original spelling. Only accept wrapping at existing boundaries.
    pub(super) fn matches_text(
        address: &str,
        custom: &SceneFields,
        fields: &SceneFields,
        display: &str,
    ) -> bool {
        let is_text = |record: &SceneFields, name| {
            token(record, name).is_some_and(|raw| raw.starts_with('"'))
        };
        if !Self::valid(address) || !is_text(custom, "ctReference") || !is_text(fields, "text") {
            return false;
        }
        if non_null(fields, "originalText").is_none() {
            return display == address;
        }
        if !is_text(fields, "originalText")
            || string(fields, "originalText").as_deref() != Some(address)
        {
            return false;
        }
        let mut rest = address;
        for line in display.split('\n') {
            if line.is_empty() {
                return false;
            }
            let Some(next) = rest
                .strip_prefix(line)
                .or_else(|| rest.trim_start().strip_prefix(line))
            else {
                return false;
            };
            rest = next;
        }
        rest.is_empty()
    }
}

impl FromStr for CanvasResourceAddress {
    type Err = Report;

    fn from_str(value: &str) -> Result<Self> {
        value.to_owned().try_into()
    }
}

impl TryFrom<String> for CanvasResourceAddress {
    type Error = Report;

    fn try_from(value: String) -> Result<Self> {
        ensure!(Self::valid(&value), Self::REQUIREMENTS);
        Ok(Self(value))
    }
}

impl TryFrom<AddressToken> for CanvasResourceAddress {
    type Error = Report;

    fn try_from(value: AddressToken) -> Result<Self> {
        let raw = value.as_str();
        ensure!(
            json_token(raw).starts_with('"'),
            "A CT address must be a string"
        );
        facet_json::from_str::<String>(raw)?.try_into()
    }
}

impl TryFrom<&CanvasResourceAddress> for AddressToken {
    type Error = Report;

    fn try_from(value: &CanvasResourceAddress) -> Result<Self> {
        Ok(Self::from_owned(facet_json::to_string(&value.0)?))
    }
}

cloud_terrastodon_registry::register_thing!(CanvasResourceAddress);
