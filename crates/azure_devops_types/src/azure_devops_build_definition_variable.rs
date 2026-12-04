use crate::azure_devops_build_definition_variable_wire::AzureDevOpsBuildDefinitionVariableWire;
use arbitrary::Arbitrary;
use facet::Facet;

/// A variable stored on a build definition.
///
/// Microsoft documentation: [schema](https://learn.microsoft.com/en-us/rest/api/azure/devops/build/definitions/get?view=azure-devops-rest-7.1#builddefinitionvariable).
#[derive(Debug, Clone, PartialEq, Eq, Facet)]
#[facet(proxy = AzureDevOpsBuildDefinitionVariableWire)]
pub struct AzureDevOpsBuildDefinitionVariable {
    /// Present only when the service reports a value that is not marked secret.
    #[facet(sensitive)]
    pub value: Option<String>,
    pub is_secret: Option<bool>,
    pub allow_override: Option<bool>,
}

impl From<AzureDevOpsBuildDefinitionVariableWire> for AzureDevOpsBuildDefinitionVariable {
    fn from(wire: AzureDevOpsBuildDefinitionVariableWire) -> Self {
        Self {
            value: if wire.is_secret == Some(true) {
                None
            } else {
                wire.value
            },
            is_secret: wire.is_secret,
            allow_override: wire.allow_override,
        }
    }
}

impl From<&AzureDevOpsBuildDefinitionVariable> for AzureDevOpsBuildDefinitionVariableWire {
    fn from(variable: &AzureDevOpsBuildDefinitionVariable) -> Self {
        Self {
            value: variable.visible_value().map(str::to_owned),
            is_secret: variable.is_secret,
            allow_override: variable.allow_override,
        }
    }
}

impl AzureDevOpsBuildDefinitionVariable {
    pub fn visible_value(&self) -> Option<&str> {
        if self.is_secret == Some(true) {
            None
        } else {
            self.value.as_deref()
        }
    }
}

impl<'a> Arbitrary<'a> for AzureDevOpsBuildDefinitionVariable {
    fn arbitrary(input: &mut arbitrary::Unstructured<'a>) -> arbitrary::Result<Self> {
        Ok(AzureDevOpsBuildDefinitionVariableWire::arbitrary(input)?.into())
    }
}

cloud_terrastodon_registry::register_thing!(AzureDevOpsBuildDefinitionVariable);
cloud_terrastodon_registry::register_arbitrary!(AzureDevOpsBuildDefinitionVariable);

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn definition_variables_ignore_values_returned_for_secrets() -> eyre::Result<()> {
        let secret: AzureDevOpsBuildDefinitionVariable =
            facet_json::from_str(r#"{"isSecret":true,"value":"should-be-discarded"}"#)?;
        assert!(secret.value.is_none());
        assert!(!facet_json::to_string(&secret)?.contains("should-be-discarded"));

        let plain: AzureDevOpsBuildDefinitionVariable =
            facet_json::from_str(r#"{"isSecret":false,"value":"visible"}"#)?;
        assert_eq!(plain.visible_value(), Some("visible"));
        Ok(())
    }
}
