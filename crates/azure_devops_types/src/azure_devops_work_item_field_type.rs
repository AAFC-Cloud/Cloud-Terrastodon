use arbitrary::Arbitrary;
use facet::Facet;

/// Field values documented by Azure DevOps [Work Item Tracking Process](https://learn.microsoft.com/en-us/rest/api/azure/devops/processes/fields/list?view=azure-devops-rest-7.1#fieldtype).
#[derive(Debug, Clone, PartialEq, Eq, Arbitrary, Facet)]
#[facet(proxy = String)]
#[repr(C)]
pub enum AzureDevOpsWorkItemFieldType {
    String,
    Integer,
    DateTime,
    PlainText,
    Html,
    TreePath,
    History,
    Double,
    Guid,
    Boolean,
    Identity,
    PicklistInteger,
    PicklistString,
    PicklistDouble,
    #[arbitrary(skip)]
    Unknown(String),
}

impl AzureDevOpsWorkItemFieldType {
    pub fn as_str(&self) -> &str {
        match self {
            Self::String => "string",
            Self::Integer => "integer",
            Self::DateTime => "dateTime",
            Self::PlainText => "plainText",
            Self::Html => "html",
            Self::TreePath => "treePath",
            Self::History => "history",
            Self::Double => "double",
            Self::Guid => "guid",
            Self::Boolean => "boolean",
            Self::Identity => "identity",
            Self::PicklistInteger => "picklistInteger",
            Self::PicklistString => "picklistString",
            Self::PicklistDouble => "picklistDouble",
            Self::Unknown(value) => value,
        }
    }
}

impl From<String> for AzureDevOpsWorkItemFieldType {
    fn from(value: String) -> Self {
        match value.as_str() {
            "string" => Self::String,
            "integer" => Self::Integer,
            "dateTime" => Self::DateTime,
            "plainText" => Self::PlainText,
            "html" => Self::Html,
            "treePath" => Self::TreePath,
            "history" => Self::History,
            "double" => Self::Double,
            "guid" => Self::Guid,
            "boolean" => Self::Boolean,
            "identity" => Self::Identity,
            "picklistInteger" => Self::PicklistInteger,
            "picklistString" => Self::PicklistString,
            "picklistDouble" => Self::PicklistDouble,
            _ => {
                #[cfg(debug_assertions)]
                unreachable!(
                    "Unmodeled {} value: {value:?}",
                    std::any::type_name::<Self>()
                );
                #[cfg(not(debug_assertions))]
                Self::Unknown(value)
            }
        }
    }
}

impl From<&AzureDevOpsWorkItemFieldType> for String {
    fn from(value: &AzureDevOpsWorkItemFieldType) -> Self {
        value.as_str().to_owned()
    }
}

cloud_terrastodon_registry::register_thing!(AzureDevOpsWorkItemFieldType);
cloud_terrastodon_registry::register_arbitrary!(AzureDevOpsWorkItemFieldType);
