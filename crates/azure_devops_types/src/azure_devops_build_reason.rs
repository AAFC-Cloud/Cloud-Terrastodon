use arbitrary::Arbitrary;
use facet::Facet;

/// The event or operation that queued a build.
/// [Azure DevOps Builds List 7.1](https://learn.microsoft.com/en-us/rest/api/azure/devops/build/builds/list?view=azure-devops-rest-7.1#buildreason)
#[derive(Debug, Clone, PartialEq, Eq, Arbitrary, Facet)]
#[facet(proxy = String)]
#[repr(C)]
pub enum AzureDevOpsBuildReason {
    None,
    Manual,
    IndividualCi,
    BatchedCi,
    Schedule,
    ScheduleForced,
    UserCreated,
    ValidateShelveset,
    CheckInShelveset,
    PullRequest,
    BuildCompletion,
    ResourceTrigger,
    Triggered,
    All,
    #[arbitrary(skip)]
    Unknown(String),
}

impl From<String> for AzureDevOpsBuildReason {
    fn from(value: String) -> Self {
        match value.as_str() {
            "none" => Self::None,
            "manual" => Self::Manual,
            "individualCI" => Self::IndividualCi,
            "batchedCI" => Self::BatchedCi,
            "schedule" => Self::Schedule,
            "scheduleForced" => Self::ScheduleForced,
            "userCreated" => Self::UserCreated,
            "validateShelveset" => Self::ValidateShelveset,
            "checkInShelveset" => Self::CheckInShelveset,
            "pullRequest" => Self::PullRequest,
            "buildCompletion" => Self::BuildCompletion,
            "resourceTrigger" => Self::ResourceTrigger,
            "triggered" => Self::Triggered,
            "all" => Self::All,
            _ => {
                #[cfg(debug_assertions)]
                unreachable!("Unknown {} value: {value:?}", std::any::type_name::<Self>());
                #[cfg(not(debug_assertions))]
                Self::Unknown(value)
            }
        }
    }
}

impl From<&AzureDevOpsBuildReason> for String {
    fn from(value: &AzureDevOpsBuildReason) -> Self {
        match value {
            AzureDevOpsBuildReason::None => "none",
            AzureDevOpsBuildReason::Manual => "manual",
            AzureDevOpsBuildReason::IndividualCi => "individualCI",
            AzureDevOpsBuildReason::BatchedCi => "batchedCI",
            AzureDevOpsBuildReason::Schedule => "schedule",
            AzureDevOpsBuildReason::ScheduleForced => "scheduleForced",
            AzureDevOpsBuildReason::UserCreated => "userCreated",
            AzureDevOpsBuildReason::ValidateShelveset => "validateShelveset",
            AzureDevOpsBuildReason::CheckInShelveset => "checkInShelveset",
            AzureDevOpsBuildReason::PullRequest => "pullRequest",
            AzureDevOpsBuildReason::BuildCompletion => "buildCompletion",
            AzureDevOpsBuildReason::ResourceTrigger => "resourceTrigger",
            AzureDevOpsBuildReason::Triggered => "triggered",
            AzureDevOpsBuildReason::All => "all",
            AzureDevOpsBuildReason::Unknown(value) => value,
        }
        .to_owned()
    }
}

cloud_terrastodon_registry::register_thing!(AzureDevOpsBuildReason);
cloud_terrastodon_registry::register_arbitrary!(AzureDevOpsBuildReason);
