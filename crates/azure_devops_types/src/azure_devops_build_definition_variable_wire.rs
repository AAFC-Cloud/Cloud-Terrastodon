use arbitrary::Arbitrary;
use facet::Facet;

/// The platform's wire format, decoded through the variable's redaction boundary.
#[derive(Arbitrary, Facet)]
#[facet(rename_all = "camelCase")]
#[cfg_attr(debug_assertions, facet(deny_unknown_fields))]
pub(crate) struct AzureDevOpsBuildDefinitionVariableWire {
    #[facet(sensitive)]
    pub value: Option<String>,
    pub is_secret: Option<bool>,
    pub allow_override: Option<bool>,
}
