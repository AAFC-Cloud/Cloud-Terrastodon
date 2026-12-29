use crate::portal_page::PortalPage;
use crate::portal_tab_target::PortalTabTarget;
use cloud_terrastodon_azure::PercentDecodeExt;
use cloud_terrastodon_azure::Scope;
use cloud_terrastodon_azure::ScopeImpl;

/// Only construct navigation targets with known read-only routes. Canvas text
/// (including text from imported drawings) never goes to the command runner.
pub(super) fn target(address: &str) -> Option<PortalTabTarget> {
    if let Some(route) = address.strip_prefix("ct://") {
        let (kind, id) = route.split_once('/')?;
        return Some(match kind {
            "page" => PortalTabTarget::Page(
                PortalPage::ALL
                    .into_iter()
                    .find(|page| page.title() == id)?,
            ),
            "entra-group" => PortalTabTarget::EntraGroup(id.parse().ok()?),
            "entra-user" => PortalTabTarget::EntraUser(id.parse().ok()?),
            "entra-app" => PortalTabTarget::EntraAppRegistration(id.parse().ok()?),
            "entra-principal" => PortalTabTarget::EntraServicePrincipal(id.parse().ok()?),
            "tenant" => PortalTabTarget::AzureTenant(id.parse().ok()?),
            _ => return None,
        });
    }
    // Older cards retained the active omnibar format when dropped.
    let decoded;
    let path = if let Some(fragment) = address.strip_prefix("https://portal.azure.com/#") {
        let path = fragment
            .split_once("/resource")?
            .1
            .strip_suffix("/overview")?;
        decoded = path.percent_decode().ok()?;
        &*decoded
    } else if let Some(args) = address.strip_prefix("ct az resource show ") {
        args.split_once("--resource ")?.1.trim_matches('\'')
    } else {
        address
    };
    if !path.starts_with('/') {
        return None;
    }
    let scope = ScopeImpl::try_from_expanded(path).ok()?;
    if matches!(scope, ScopeImpl::Unknown(_)) {
        return None;
    }
    Some(PortalTabTarget::from_arm_scope(&scope))
}

pub(super) fn address(target: &PortalTabTarget) -> Option<String> {
    Some(match target {
        PortalTabTarget::ResourceGroup(id) => id.expanded_form(),
        PortalTabTarget::Subscription(id) => id.expanded_form(),
        PortalTabTarget::ManagementGroup(id) => id.expanded_form(),
        PortalTabTarget::StorageAccount(id) => id.expanded_form(),
        PortalTabTarget::Resource(id) => id.expanded_form(),
        PortalTabTarget::ResourceOutput { resource, .. } => return address(&resource.overview()),
        PortalTabTarget::ScopeView { scope, .. } => scope.arm_scope().expanded_form(),
        PortalTabTarget::Page(page) => format!("ct://page/{}", page.title()),
        PortalTabTarget::EntraGroup(id)
        | PortalTabTarget::EntraGroupSection { group_id: id, .. } => {
            format!("ct://entra-group/{id}")
        }
        PortalTabTarget::EntraUser(id) => format!("ct://entra-user/{id}"),
        PortalTabTarget::EntraServicePrincipal(id) => format!("ct://entra-principal/{id}"),
        PortalTabTarget::EntraAppRegistration(id) => format!("ct://entra-app/{id}"),
        PortalTabTarget::AzureTenant(id) => format!("ct://tenant/{id}"),
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn user_card_retains_the_object_id_instead_of_resolving_me() {
        let user =
            PortalTabTarget::EntraUser("12345678-1234-4567-8901-123456789abc".parse().unwrap());
        let link = address(&user).unwrap();
        assert_ne!(
            Some(&link),
            address(&PortalTabTarget::Page(PortalPage::EntraMyUser)).as_ref()
        );
        assert_eq!(target(&link), Some(user));
    }

    #[test]
    fn resource_group_links_are_typed_and_commands_stay_inert() {
        let id = "/subscriptions/00000000-0000-0000-0000-000000000001/resourceGroups/synthetic-rg";
        let group = target(id).unwrap();
        assert!(matches!(group, PortalTabTarget::ResourceGroup(_)));
        assert_eq!(group.title(), "synthetic-rg");
        assert_eq!(address(&group).as_deref(), Some(id));
        assert_eq!(
            target(&format!("ct az resource show --resource {id}")),
            Some(group.clone())
        );
        assert_eq!(
            target(&format!(
                "https://portal.azure.com/#@example/resource{id}/overview"
            )),
            Some(group)
        );
        let encoded = "https://portal.azure.com/#@example/resource/subscriptions/00000000-0000-0000-0000-000000000001/resourceGroups/%C3%A9quipe%28test%29/overview";
        assert_eq!(target(encoded).unwrap().title(), "équipe(test)");
        assert!(target("ct az resource delete --resource /test").is_none());
        assert!(target("file:///tmp/data").is_none());
    }
}
