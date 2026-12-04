use cloud_terrastodon_azure::EntraDirectoryObject;
use cloud_terrastodon_azure::uuid::Uuid;
use cloud_terrastodon_azure_devops::AzureDevOpsBuildDefinition;
use cloud_terrastodon_azure_devops::AzureDevOpsBuildDefinitionVariable;
use facet::Facet;
use std::collections::HashMap;
use std::sync::Arc;

/// A pipeline definition variable with its literal value and any matching Entra object.
#[derive(Debug, Facet)]
pub struct AzureDevOpsPipelineVariable {
    pub name: String,
    pub value: Option<String>,
    pub is_secret: bool,
    pub allow_override: Option<bool>,
    pub directory_object: Option<Arc<EntraDirectoryObject>>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_secret_guid_is_never_a_directory_lookup_candidate() {
        let mut variable = AzureDevOpsBuildDefinitionVariable {
            value: Some("00000000-0000-0000-0000-000000000001".to_owned()),
            is_secret: Some(true),
            allow_override: None,
        };
        assert_eq!(AzureDevOpsPipelineVariable::directory_id(&variable), None);
        variable.is_secret = Some(false);
        assert_eq!(
            AzureDevOpsPipelineVariable::directory_id(&variable),
            Some(Uuid::from_u128(1))
        );
    }
}

impl AzureDevOpsPipelineVariable {
    /// IDs are candidate lookups only. A GUID can also be an unrelated value.
    pub fn directory_ids(definition: &AzureDevOpsBuildDefinition) -> Vec<Uuid> {
        definition
            .variables
            .iter()
            .flat_map(|variables| variables.values())
            .filter_map(Self::directory_id)
            .collect()
    }

    pub fn list(
        definition: &AzureDevOpsBuildDefinition,
        objects: Option<&HashMap<Uuid, Arc<EntraDirectoryObject>>>,
    ) -> Vec<Self> {
        definition
            .variables
            .iter()
            .flat_map(|variables| variables.iter())
            .map(|(name, variable)| {
                Self {
                    name: name.clone(),
                    value: variable.visible_value().map(str::to_owned),
                    is_secret: variable.is_secret == Some(true),
                    allow_override: variable.allow_override,
                    directory_object: Self::directory_id(variable)
                        .and_then(|id| objects?.get(&id).cloned()),
                }
            })
            .collect()
    }

    fn directory_id(variable: &AzureDevOpsBuildDefinitionVariable) -> Option<Uuid> {
        variable.visible_value()?.parse().ok()
    }
}
