use crate::AzureDevOpsJsonPatch;
use crate::AzureDevOpsJsonPatchOperation;
use crate::AzureDevOpsWorkItemFieldName;
use crate::AzureDevOpsWorkItemPatchFields;
use arbitrary::Arbitrary;
use cloud_terrastodon_azure_types::ArbitraryJson;
use eyre::Result;
use eyre::ensure;
use facet::Facet;
use std::collections::BTreeMap;

/// Field changes from the work item editor, encoded as a [work item update](https://learn.microsoft.com/en-us/rest/api/azure/devops/wit/work-items/update?view=azure-devops-rest-7.1).
/// An omitted field leaves its saved value in place. An empty description clears it.
#[derive(Debug, Clone, Default, PartialEq, Eq, Arbitrary, Facet)]
pub struct AzureDevOpsWorkItemEdits {
    pub title: Option<String>,
    /// Preserve the original field's formatting, such as HTML or Markdown.
    pub description: Option<String>,
    pub state: Option<String>,
    /// Dirty fields keyed by reference name. A missing value clears that field.
    #[facet(default)]
    pub additional_fields: BTreeMap<AzureDevOpsWorkItemFieldName, Option<ArbitraryJson>>,
}

impl AzureDevOpsWorkItemEdits {
    pub fn into_patch(self) -> Result<AzureDevOpsJsonPatch> {
        ensure!(
            self.title
                .as_ref()
                .is_none_or(|title| !title.trim().is_empty()),
            "Work item title must not be empty"
        );
        ensure!(
            self.state
                .as_ref()
                .is_none_or(|state| !state.trim().is_empty()),
            "Work item state must not be empty"
        );
        let standard_fields = [
            ("System.Title", self.title),
            ("System.Description", self.description),
            ("System.State", self.state),
        ];
        ensure!(
            standard_fields
                .iter()
                .all(|(field, _)| !self.additional_fields.contains_key(*field)),
            "Additional edits cannot duplicate the standard editor fields"
        );
        let fields: AzureDevOpsWorkItemPatchFields = standard_fields
            .into_iter()
            .filter_map(|(field, value)| Some((field, value?)))
            .map(|(field, value)| {
                eyre::Ok((field.parse()?, ArbitraryJson::try_from_facet(&value)?))
            })
            .collect::<Result<_>>()?;
        let additional = self.additional_fields.into_iter().map(|(field, value)| {
            let path = field.json_patch_path();
            match value {
                Some(value) => AzureDevOpsJsonPatchOperation::Add { path, value },
                None => AzureDevOpsJsonPatchOperation::Remove { path },
            }
        });
        AzureDevOpsJsonPatch::new(fields.into_patch_operations().chain(additional).collect())
    }
}

cloud_terrastodon_registry::register_thing!(AzureDevOpsWorkItemEdits);
cloud_terrastodon_registry::register_arbitrary!(AzureDevOpsWorkItemEdits);

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn omitted_work_item_fields_are_preserved_while_empty_description_clears() -> Result<()> {
        assert!(AzureDevOpsWorkItemEdits::default().into_patch().is_err());
        let patch = AzureDevOpsWorkItemEdits {
            description: Some(String::new()),
            ..Default::default()
        }
        .into_patch()?;
        let [AzureDevOpsJsonPatchOperation::Add { path, value }] = &*patch else {
            panic!("expected only a description edit");
        };
        assert_eq!(path, "/fields/System.Description");
        assert_eq!(value.as_str(), "\"\"");
        Ok(())
    }

    #[test]
    fn custom_field_changes_distinguish_false_from_removal() -> Result<()> {
        let patch = AzureDevOpsWorkItemEdits {
            additional_fields: BTreeMap::from([
                (
                    "Custom.RequiresApproval".parse()?,
                    Some(ArbitraryJson::try_from_facet(&false)?),
                ),
                ("Custom.TeamContact".parse()?, None),
            ]),
            ..Default::default()
        }
        .into_patch()?;
        let [
            AzureDevOpsJsonPatchOperation::Add { path: set, value },
            AzureDevOpsJsonPatchOperation::Remove { path: clear },
        ] = &*patch
        else {
            panic!("expected one typed update and one removal");
        };
        assert_eq!(set, "/fields/Custom.RequiresApproval");
        assert_eq!(value.as_str(), "false");
        assert_eq!(clear, "/fields/Custom.TeamContact");
        Ok(())
    }
}
