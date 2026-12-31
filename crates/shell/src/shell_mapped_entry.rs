use crate::ShellPipelineShape;
use cloud_terrastodon_app::CliOutput;
use cloud_terrastodon_app::OutputFormat;
use cloud_terrastodon_auth_types::AzureBearerAuthenticationSelection;
use cloud_terrastodon_execution::ValueProvenance;
use eyre::Result;
use eyre::eyre;
use facet::Facet;
use facet::Shape;
use facet_value::Value;
use teamy_cancellation::CancellationScope;

/// One association between a map input item and its evaluated result.
///
/// Both sides retain their structured values. Entries allow repeated keys
/// and keys that are themselves records or lists.
#[derive(Debug, Facet)]
pub struct ShellMappedEntry {
    pub key: Value,
    pub value: Value,
    /// The directory account captured by the selection that supplied this key.
    #[facet(skip)]
    pub key_account: Option<AzureBearerAuthenticationSelection>,
    /// Facet identity before the key was materialized as a dynamic value.
    #[facet(skip, opaque, default)]
    pub key_shape: Option<&'static Shape>,
    /// The bound row pipeline can describe projected lists even when empty.
    #[facet(skip, opaque, default)]
    pub value_shape: Option<ShellPipelineShape>,
}

impl ShellMappedEntry {
    pub(crate) fn materialize_result(
        output: CliOutput,
        scope: &CancellationScope,
    ) -> Result<(Value, ValueProvenance)> {
        let value = if let Some(result) = output.peek_facet().filter(|peek| {
            matches!(
                peek.shape().def,
                facet::Def::Result(_) | facet::Def::Option(_)
            )
        }) {
            crate::result_projection::ResultProjection::materialize(result)?
        } else if let Some(value) = output
            .peek_facet()
            .and_then(|peek| peek.get::<Value>().ok())
        {
            value.clone()
        } else {
            // Use the JSON codec so types with raw JSON proxies (such as Graph
            // directory objects) remain structured objects in the mapped result.
            let json = output
                .render(Some(OutputFormat::Json), false, scope)?
                .ok_or_else(|| eyre!("map did not produce a structured result"))?;
            facet_json::from_str(&json)?
        };
        let p = output.provenance().clone();
        output.into_result()?;
        Ok((value, p))
    }
}
