use arbitrary::Arbitrary;
use facet::Facet;
use std::fmt;

/// Outcome of a build timeline record.
/// [Azure DevOps TaskResult 7.1](https://learn.microsoft.com/en-us/rest/api/azure/devops/build/timeline/get?view=azure-devops-rest-7.1#taskresult)
/// Manual-queue variants are also defined by the [Microsoft SDK](https://github.com/microsoft/azure-devops-node-api/blob/master/api/interfaces/BuildInterfaces.ts).
#[derive(Debug, Clone, PartialEq, Eq, Hash, Arbitrary, Facet)]
#[facet(proxy = String)]
#[repr(C)]
pub enum AzureDevOpsBuildTimelineResult {
    Succeeded,
    SucceededWithIssues,
    Failed,
    Canceled,
    Skipped,
    Abandoned,
    ManuallyQueued,
    DependentOnManualQueue,
    #[arbitrary(skip)]
    Unknown(String),
}

impl AzureDevOpsBuildTimelineResult {
    pub fn as_str(&self) -> &str {
        match self {
            Self::Succeeded => "succeeded",
            Self::SucceededWithIssues => "succeededWithIssues",
            Self::Failed => "failed",
            Self::Canceled => "canceled",
            Self::Skipped => "skipped",
            Self::Abandoned => "abandoned",
            Self::ManuallyQueued => "manuallyQueued",
            Self::DependentOnManualQueue => "dependentOnManualQueue",
            Self::Unknown(value) => value,
        }
    }
}

impl From<String> for AzureDevOpsBuildTimelineResult {
    fn from(value: String) -> Self {
        match value.as_str() {
            "succeeded" => Self::Succeeded,
            "succeededWithIssues" => Self::SucceededWithIssues,
            "failed" => Self::Failed,
            "canceled" => Self::Canceled,
            "skipped" => Self::Skipped,
            "abandoned" => Self::Abandoned,
            "manuallyQueued" => Self::ManuallyQueued,
            "dependentOnManualQueue" => Self::DependentOnManualQueue,
            _ => {
                #[cfg(debug_assertions)]
                unreachable!("Unknown {} value: {value:?}", std::any::type_name::<Self>());
                #[cfg(not(debug_assertions))]
                Self::Unknown(value)
            }
        }
    }
}

impl From<&AzureDevOpsBuildTimelineResult> for String {
    fn from(value: &AzureDevOpsBuildTimelineResult) -> Self {
        value.as_str().to_owned()
    }
}

impl fmt::Display for AzureDevOpsBuildTimelineResult {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

cloud_terrastodon_registry::register_thing!(AzureDevOpsBuildTimelineResult);
cloud_terrastodon_registry::register_arbitrary!(AzureDevOpsBuildTimelineResult);
