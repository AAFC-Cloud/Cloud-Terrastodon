use arbitrary::Arbitrary;
use facet::Facet;
use std::fmt;

/// Execution state of a build timeline record.
/// [Azure DevOps TimelineRecordState 7.1](https://learn.microsoft.com/en-us/rest/api/azure/devops/build/timeline/get?view=azure-devops-rest-7.1#timelinerecordstate)
#[derive(Debug, Clone, PartialEq, Eq, Hash, Arbitrary, Facet)]
#[facet(proxy = String)]
#[repr(C)]
pub enum AzureDevOpsBuildTimelineState {
    Pending,
    InProgress,
    Completed,
    #[arbitrary(skip)]
    Unknown(String),
}

impl AzureDevOpsBuildTimelineState {
    pub fn as_str(&self) -> &str {
        match self {
            Self::Pending => "pending",
            Self::InProgress => "inProgress",
            Self::Completed => "completed",
            Self::Unknown(value) => value,
        }
    }
}

impl From<String> for AzureDevOpsBuildTimelineState {
    fn from(value: String) -> Self {
        match value.as_str() {
            "pending" => Self::Pending,
            "inProgress" => Self::InProgress,
            "completed" => Self::Completed,
            _ => {
                #[cfg(debug_assertions)]
                unreachable!("Unknown {} value: {value:?}", std::any::type_name::<Self>());
                #[cfg(not(debug_assertions))]
                Self::Unknown(value)
            }
        }
    }
}

impl From<&AzureDevOpsBuildTimelineState> for String {
    fn from(value: &AzureDevOpsBuildTimelineState) -> Self {
        value.as_str().to_owned()
    }
}

impl fmt::Display for AzureDevOpsBuildTimelineState {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

cloud_terrastodon_registry::register_thing!(AzureDevOpsBuildTimelineState);
cloud_terrastodon_registry::register_arbitrary!(AzureDevOpsBuildTimelineState);
