use cloud_terrastodon_azure::ArbitraryJson;
use cloud_terrastodon_azure_devops::AzureDevOpsWorkItem;
use cloud_terrastodon_azure_devops::AzureDevOpsWorkItemEdits;
use cloud_terrastodon_azure_devops::AzureDevOpsWorkItemFieldName;
use std::collections::BTreeMap;

/// The editable fields of a work item, kept beside the server revision they came from.
pub(crate) struct AzureDevOpsWorkItemDraft {
    pub title: String,
    pub state: String,
    pub description: String,
    additional_fields: BTreeMap<AzureDevOpsWorkItemFieldName, Option<ArbitraryJson>>,
}

impl From<&AzureDevOpsWorkItem> for AzureDevOpsWorkItemDraft {
    fn from(item: &AzureDevOpsWorkItem) -> Self {
        Self {
            title: item.fields.title.clone().unwrap_or_default(),
            state: item.fields.state.clone().unwrap_or_default(),
            description: item.fields.description.clone().unwrap_or_default(),
            additional_fields: BTreeMap::new(),
        }
    }
}

impl AzureDevOpsWorkItemDraft {
    pub fn has_changes(&self, item: &AzureDevOpsWorkItem) -> bool {
        field_changed(&self.title, item.fields.title.as_deref())
            || field_changed(&self.state, item.fields.state.as_deref())
            || field_changed(&self.description, item.fields.description.as_deref())
            || !self.additional_fields.is_empty()
    }

    pub fn validation_error(&self, item: &AzureDevOpsWorkItem) -> Option<&'static str> {
        if field_changed(&self.title, item.fields.title.as_deref()) && self.title.trim().is_empty()
        {
            Some("Enter a title before saving.")
        } else if field_changed(&self.state, item.fields.state.as_deref())
            && self.state.trim().is_empty()
        {
            Some("Enter a state before saving.")
        } else {
            None
        }
    }

    pub fn edits(&self, item: &AzureDevOpsWorkItem) -> AzureDevOpsWorkItemEdits {
        AzureDevOpsWorkItemEdits {
            title: field_changed(&self.title, item.fields.title.as_deref())
                .then(|| self.title.clone()),
            state: field_changed(&self.state, item.fields.state.as_deref())
                .then(|| self.state.clone()),
            description: field_changed(&self.description, item.fields.description.as_deref())
                .then(|| self.description.clone()),
            additional_fields: self.additional_fields.clone(),
        }
    }

    pub fn field<'a>(
        &'a self,
        name: &AzureDevOpsWorkItemFieldName,
        saved: Option<&'a ArbitraryJson>,
    ) -> Option<&'a ArbitraryJson> {
        self.additional_fields
            .get(name)
            .map_or(saved, Option::as_ref)
    }

    pub fn set_field(
        &mut self,
        name: &AzureDevOpsWorkItemFieldName,
        value: Option<ArbitraryJson>,
        saved: Option<&ArbitraryJson>,
    ) {
        if value.as_ref() == saved {
            self.additional_fields.remove(name);
        } else {
            self.additional_fields.insert(name.clone(), value);
        }
    }
}

fn field_changed(draft: &str, saved: Option<&str>) -> bool {
    draft != saved.unwrap_or_default()
}
