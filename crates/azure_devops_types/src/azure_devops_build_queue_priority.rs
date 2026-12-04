use arbitrary::Arbitrary;
use facet::Facet;

/// The priority of a queued build.
/// [Azure DevOps Builds List 7.1](https://learn.microsoft.com/en-us/rest/api/azure/devops/build/builds/list?view=azure-devops-rest-7.1#queuepriority)
#[derive(Debug, Clone, PartialEq, Eq, Arbitrary, Facet)]
#[facet(proxy = String)]
#[repr(C)]
pub enum AzureDevOpsBuildQueuePriority {
    Low,
    BelowNormal,
    Normal,
    AboveNormal,
    High,
    #[arbitrary(skip)]
    Unknown(String),
}

impl From<String> for AzureDevOpsBuildQueuePriority {
    fn from(value: String) -> Self {
        match value.as_str() {
            "low" => Self::Low,
            "belowNormal" => Self::BelowNormal,
            "normal" => Self::Normal,
            "aboveNormal" => Self::AboveNormal,
            "high" => Self::High,
            _ => {
                #[cfg(debug_assertions)]
                unreachable!("Unknown {} value: {value:?}", std::any::type_name::<Self>());
                #[cfg(not(debug_assertions))]
                Self::Unknown(value)
            }
        }
    }
}

impl From<&AzureDevOpsBuildQueuePriority> for String {
    fn from(value: &AzureDevOpsBuildQueuePriority) -> Self {
        match value {
            AzureDevOpsBuildQueuePriority::Low => "low",
            AzureDevOpsBuildQueuePriority::BelowNormal => "belowNormal",
            AzureDevOpsBuildQueuePriority::Normal => "normal",
            AzureDevOpsBuildQueuePriority::AboveNormal => "aboveNormal",
            AzureDevOpsBuildQueuePriority::High => "high",
            AzureDevOpsBuildQueuePriority::Unknown(value) => value,
        }
        .to_owned()
    }
}

cloud_terrastodon_registry::register_thing!(AzureDevOpsBuildQueuePriority);
cloud_terrastodon_registry::register_arbitrary!(AzureDevOpsBuildQueuePriority);
