use eyre::Result;
use eyre::WrapErr;
use facet::Facet;
use facet_value::Value;

/// Facet-backed canonical structural representation of an operation's arguments.
///
/// Aliases and alternate selector spellings are resolved locally to canonical
/// values (such as GUIDs and normalized URLs) so authorization rules and stored
/// permits compare structural equivalence without raw CLI string round-trips.
#[derive(Debug, Clone, PartialEq, Eq, Facet)]
pub struct CanonicalOperationArguments {
    pub value: Value,
}

impl CanonicalOperationArguments {
    /// Wrap a canonicalized Facet [`Value`].
    #[must_use]
    pub const fn new(value: Value) -> Self {
        Self { value }
    }

    /// Borrow the underlying canonical Facet [`Value`].
    #[must_use]
    pub const fn as_value(&self) -> &Value {
        &self.value
    }

    /// Serialize these canonical arguments as compact JSON.
    pub fn to_json_string(&self) -> Result<String> {
        facet_json::to_string(&self.value)
            .wrap_err("serializing canonical operation arguments to JSON")
    }

    /// Deserialize canonical arguments from a JSON document.
    pub fn from_json_str(json: &str) -> Result<Self> {
        let value: Value = facet_json::from_str(json)
            .wrap_err("deserializing canonical operation arguments from JSON")?;
        Ok(Self { value })
    }
}

cloud_terrastodon_registry::register_thing!(CanonicalOperationArguments);
