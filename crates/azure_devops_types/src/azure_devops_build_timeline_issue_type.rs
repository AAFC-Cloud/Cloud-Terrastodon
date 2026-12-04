use arbitrary::Arbitrary;
use facet::Facet;
use std::fmt;

/// Severity of a build timeline issue.
/// [Azure DevOps IssueType 7.1](https://learn.microsoft.com/en-us/rest/api/azure/devops/build/timeline/get?view=azure-devops-rest-7.1#issuetype)
#[derive(Debug, Clone, PartialEq, Eq, Hash, Arbitrary, Facet)]
#[facet(proxy = String)]
#[repr(C)]
pub enum AzureDevOpsBuildTimelineIssueType {
    Error,
    Warning,
    #[arbitrary(skip)]
    Unknown(String),
}

impl AzureDevOpsBuildTimelineIssueType {
    pub fn as_str(&self) -> &str {
        match self {
            Self::Error => "error",
            Self::Warning => "warning",
            Self::Unknown(value) => value,
        }
    }
}

impl From<String> for AzureDevOpsBuildTimelineIssueType {
    fn from(value: String) -> Self {
        match value.as_str() {
            "error" => Self::Error,
            "warning" => Self::Warning,
            _ => {
                #[cfg(debug_assertions)]
                unreachable!("Unknown {} value: {value:?}", std::any::type_name::<Self>());
                #[cfg(not(debug_assertions))]
                Self::Unknown(value)
            }
        }
    }
}

impl From<&AzureDevOpsBuildTimelineIssueType> for String {
    fn from(value: &AzureDevOpsBuildTimelineIssueType) -> Self {
        value.as_str().to_owned()
    }
}

impl fmt::Display for AzureDevOpsBuildTimelineIssueType {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

cloud_terrastodon_registry::register_thing!(AzureDevOpsBuildTimelineIssueType);
cloud_terrastodon_registry::register_arbitrary!(AzureDevOpsBuildTimelineIssueType);
