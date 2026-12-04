use crate::portal_tab_target::PortalTabTarget;
use cloud_terrastodon_azure::EntraDirectoryObject;
use cloud_terrastodon_azure_devops_cli::build::definition::AzureDevOpsPipelineVariable;
use facet::Facet;

/// Visible pipeline variable values and the optional navigation target for an identified object.
#[derive(Facet)]
pub(crate) struct AzureDevOpsPipelineVariableRow {
    pub name: String,
    pub value: Option<String>,
    pub rich_value: Option<String>,
    pub secret: bool,
    pub allow_override: Option<bool>,
    pub directory_target: Option<PortalTabTarget>,
}

impl From<AzureDevOpsPipelineVariable> for AzureDevOpsPipelineVariableRow {
    fn from(variable: AzureDevOpsPipelineVariable) -> Self {
        let object = variable.directory_object.as_deref();
        Self {
            name: variable.name,
            value: if variable.is_secret {
                Some("Secret".into())
            } else {
                variable.value
            },
            rich_value: object.map(|object| {
                let name = match object {
                    EntraDirectoryObject::User(user) => user.display_name.as_deref(),
                    EntraDirectoryObject::OrganizationalContact(contact) => {
                        contact.display_name.as_deref()
                    }
                    _ => object.display_name(),
                };
                name.filter(|name| !name.is_empty())
                    .unwrap_or_else(|| object.object_type().graph_type())
                    .to_owned()
            }),
            secret: variable.is_secret,
            allow_override: variable.allow_override,
            directory_target: match object {
                Some(EntraDirectoryObject::Application(app)) => {
                    Some(PortalTabTarget::EntraAppRegistration(app.id))
                }
                Some(EntraDirectoryObject::User(user)) => Some(PortalTabTarget::EntraUser(user.id)),
                Some(EntraDirectoryObject::Group(group)) => {
                    Some(PortalTabTarget::EntraGroup(group.id))
                }
                Some(EntraDirectoryObject::ServicePrincipal(principal)) => {
                    Some(PortalTabTarget::EntraServicePrincipal(principal.id))
                }
                _ => None,
            },
        }
    }
}
