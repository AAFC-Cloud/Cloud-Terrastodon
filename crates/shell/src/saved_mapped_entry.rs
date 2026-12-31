use crate::ShellMappedEntry;
use crate::saved_pipeline_shape::SavedPipelineShape;
use cloud_terrastodon_auth_types::AzureBearerAuthenticationSelection;
use cloud_terrastodon_registry::RegisteredShape;
use eyre::Result;
use facet::Facet;
use facet_value::Value;

#[derive(Debug, Clone, Facet)]
#[cfg_attr(debug_assertions, facet(deny_unknown_fields))]
pub struct SavedMappedEntry {
    pub key: Value,
    pub value: Value,
    pub key_account: Option<AzureBearerAuthenticationSelection>,
    pub key_shape: Option<RegisteredShape>,
    pub value_shape: Option<SavedPipelineShape>,
}
impl SavedMappedEntry {
    pub fn capture(entry: &ShellMappedEntry) -> Result<Self> {
        Ok(Self {
            key: entry.key.clone(),
            value: entry.value.clone(),
            key_account: entry.key_account,
            key_shape: entry
                .key_shape
                .map(SavedPipelineShape::registered)
                .transpose()?,
            value_shape: entry
                .value_shape
                .as_ref()
                .map(SavedPipelineShape::capture)
                .transpose()?,
        })
    }
    pub fn restore(self) -> ShellMappedEntry {
        ShellMappedEntry {
            key: self.key,
            value: self.value,
            key_account: self.key_account,
            key_shape: self.key_shape.map(RegisteredShape::shape),
            value_shape: self.value_shape.map(SavedPipelineShape::restore),
        }
    }
}
