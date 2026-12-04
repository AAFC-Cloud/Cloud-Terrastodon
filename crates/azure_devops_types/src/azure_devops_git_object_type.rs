use arbitrary::Arbitrary;
use facet::Facet;

/// The Git object kind exposed by [Git Items Get 7.1](https://learn.microsoft.com/en-us/rest/api/azure/devops/git/items/get?view=azure-devops-rest-7.1#gitobjecttype).
#[derive(Debug, Clone, PartialEq, Eq, Arbitrary, Facet)]
#[facet(proxy = String)]
#[repr(C)]
pub enum AzureDevOpsGitObjectType {
    Bad,
    Blob,
    Commit,
    Ext2,
    OfsDelta,
    RefDelta,
    Tag,
    Tree,
    #[arbitrary(skip)]
    Unknown(String),
}

impl From<String> for AzureDevOpsGitObjectType {
    fn from(value: String) -> Self {
        match value.as_str() {
            "bad" => Self::Bad,
            "blob" => Self::Blob,
            "commit" => Self::Commit,
            "ext2" => Self::Ext2,
            "ofsDelta" => Self::OfsDelta,
            "refDelta" => Self::RefDelta,
            "tag" => Self::Tag,
            "tree" => Self::Tree,
            _ => {
                #[cfg(debug_assertions)]
                unreachable!("Unknown {} value: {value:?}", std::any::type_name::<Self>());
                #[cfg(not(debug_assertions))]
                Self::Unknown(value)
            }
        }
    }
}

impl From<&AzureDevOpsGitObjectType> for String {
    fn from(value: &AzureDevOpsGitObjectType) -> Self {
        match value {
            AzureDevOpsGitObjectType::Bad => "bad",
            AzureDevOpsGitObjectType::Blob => "blob",
            AzureDevOpsGitObjectType::Commit => "commit",
            AzureDevOpsGitObjectType::Ext2 => "ext2",
            AzureDevOpsGitObjectType::OfsDelta => "ofsDelta",
            AzureDevOpsGitObjectType::RefDelta => "refDelta",
            AzureDevOpsGitObjectType::Tag => "tag",
            AzureDevOpsGitObjectType::Tree => "tree",
            AzureDevOpsGitObjectType::Unknown(value) => value,
        }
        .to_owned()
    }
}

cloud_terrastodon_registry::register_thing!(AzureDevOpsGitObjectType);
cloud_terrastodon_registry::register_arbitrary!(AzureDevOpsGitObjectType);
