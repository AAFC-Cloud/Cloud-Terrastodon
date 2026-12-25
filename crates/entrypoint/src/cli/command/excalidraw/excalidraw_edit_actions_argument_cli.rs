use cloud_terrastodon_excalidraw::CanvasAction;
use eyre::Report;
use eyre::Result;
use eyre::ensure;
use facet::Facet;
use std::fmt;
use std::str::FromStr;

/// An ordered, nonempty sequence of semantic actions. Retain its exact input
/// for reflection, approval and CLI regeneration without another JSON parse.
#[derive(Clone, Debug, Facet)]
#[facet(proxy = String)]
pub struct ExcalidrawEditActionsArgument {
    source: String,
    actions: Vec<CanvasAction>,
}

impl ExcalidrawEditActionsArgument {
    pub fn as_slice(&self) -> &[CanvasAction] {
        &self.actions
    }
}

impl FromStr for ExcalidrawEditActionsArgument {
    type Err = Report;

    fn from_str(value: &str) -> Result<Self> {
        value.to_owned().try_into()
    }
}

impl TryFrom<String> for ExcalidrawEditActionsArgument {
    type Error = Report;

    fn try_from(source: String) -> Result<Self> {
        let actions: Vec<CanvasAction> = facet_json::from_str(&source).map_err(|error| {
            // Figue renders the top-level Display message for a failed proxy.
            // Include the field diagnostic here and retain the cause for callers.
            let message =
                format!("Expected an array of canvas actions. {error} See docs/native-canvas.md.");
            Report::new(error).wrap_err(message)
        })?;
        ensure!(!actions.is_empty(), "Provide at least one edit");
        Ok(Self { source, actions })
    }
}

impl fmt::Display for ExcalidrawEditActionsArgument {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.source)
    }
}

impl From<&ExcalidrawEditActionsArgument> for String {
    fn from(value: &ExcalidrawEditActionsArgument) -> Self {
        value.source.clone()
    }
}

cloud_terrastodon_registry::register_thing!(ExcalidrawEditActionsArgument);
