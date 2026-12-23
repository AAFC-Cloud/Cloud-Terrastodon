use cloud_terrastodon_azure_devops::AzureDevOpsDescriptor;
use cloud_terrastodon_azure_devops::AzureDevOpsGroup;
use cloud_terrastodon_azure_devops::AzureDevOpsGroupArgument;
use cloud_terrastodon_azure_devops::AzureDevOpsGroupMember;
use eyre::Result;
use eyre::bail;
use std::collections::HashMap;
use std::sync::Arc;

/// Resolve a single group from a scoped list, rejecting ambiguous selectors.
pub(crate) fn find_matching_group(
    groups: Vec<Arc<AzureDevOpsGroup>>,
    selector: &AzureDevOpsGroupArgument,
    disambiguation_hint: &str,
) -> Result<Arc<AzureDevOpsGroup>> {
    let exact: Vec<_> = groups
        .iter()
        .filter(|group| selector.matches_exact(group))
        .cloned()
        .collect();
    let matches = if !exact.is_empty() {
        exact
    } else {
        groups
            .into_iter()
            .filter(|group| selector.matches(group))
            .collect()
    };
    match matches.as_slice() {
        [] => Err(eyre::eyre!("No group found matching '{selector}'.")),
        [group] => Ok(Arc::clone(group)),
        many => {
            let candidates = many
                .iter()
                .take(8)
                .map(|group| format!("{} ({})", group.principal_name, group.descriptor))
                .collect::<Vec<_>>()
                .join(", ");
            let remainder = many
                .len()
                .checked_sub(8)
                .filter(|remaining| *remaining > 0)
                .map_or_else(String::new, |remaining| format!(", and {remaining} more"));
            bail!(
                "Multiple groups matched '{selector}': {candidates}{remainder}. {disambiguation_hint}"
            );
        }
    }
}

/// Convert the subject-lookup membership map into a deterministically ordered list.
pub(crate) fn sort_group_members(
    members: Arc<HashMap<AzureDevOpsDescriptor, Arc<AzureDevOpsGroupMember>>>,
) -> Vec<Arc<AzureDevOpsGroupMember>> {
    let mut rows: Vec<_> = members.values().cloned().collect();
    rows.sort_by(|left, right| {
        left.display_name
            .to_ascii_lowercase()
            .cmp(&right.display_name.to_ascii_lowercase())
            .then_with(|| {
                left.principal_name
                    .to_ascii_lowercase()
                    .cmp(&right.principal_name.to_ascii_lowercase())
            })
            .then_with(|| {
                left.descriptor
                    .to_string()
                    .cmp(&right.descriptor.to_string())
            })
    });
    rows
}

#[cfg(test)]
mod tests {
    use super::*;

    fn group(display_name: &str, principal_name: &str, descriptor: &str) -> Arc<AzureDevOpsGroup> {
        Arc::new(AzureDevOpsGroup {
            description: String::new(),
            descriptor: descriptor.parse().unwrap(),
            display_name: display_name.to_owned(),
            domain: "vstfs:///Framework/IdentityDomain/example".to_owned(),
            is_cross_project: None,
            is_deleted: None,
            is_global_scope: None,
            is_restricted_visible: None,
            legacy_descriptor: None,
            local_scope_id: None,
            mail_address: None,
            origin: "vsts".to_owned(),
            origin_id: descriptor.to_owned(),
            principal_name: principal_name.to_owned(),
            scope_id: None,
            scope_name: None,
            scope_type: None,
            securing_host_id: None,
            special_type: None,
            subject_kind: "group".to_owned(),
            url: format!("https://vssps.dev.azure.com/example/_apis/Graph/Groups/{descriptor}"),
        })
    }

    #[test]
    fn rejects_ambiguous_group_display_names_with_candidates() -> Result<()> {
        let groups = vec![
            group("Contributors", "[Alpha]\\Contributors", "vssgp.alpha"),
            group("Contributors", "[Beta]\\Contributors", "vssgp.beta"),
        ];
        let error = find_matching_group(
            groups.clone(),
            &"Contributors".parse()?,
            "Specify a principal name or descriptor.",
        )
        .unwrap_err();
        let text = format!("{error:#}");
        assert!(
            text.contains("[Alpha]\\Contributors (vssgp.alpha)"),
            "{text}"
        );
        assert!(text.contains("[Beta]\\Contributors (vssgp.beta)"), "{text}");

        let resolved = find_matching_group(
            groups,
            &"[Alpha]\\Contributors".parse()?,
            "Specify a principal name or descriptor.",
        )?;
        assert_eq!(resolved.descriptor.to_string(), "vssgp.alpha");
        Ok(())
    }
}
