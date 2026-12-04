use arbitrary::Arbitrary;
use facet::Facet;

/// Queue behavior requested for a build.
/// [Azure DevOps Builds List 7.1](https://learn.microsoft.com/en-us/rest/api/azure/devops/build/builds/list?view=azure-devops-rest-7.1#queueoptions)
#[derive(Debug, Clone, PartialEq, Eq, Arbitrary, Facet)]
#[facet(proxy = String)]
#[repr(C)]
pub enum AzureDevOpsBuildQueueOptions {
    None,
    DoNotRun,
    #[arbitrary(skip)]
    Unknown(String),
}

impl From<String> for AzureDevOpsBuildQueueOptions {
    fn from(value: String) -> Self {
        match value.as_str() {
            "none" => Self::None,
            "doNotRun" => Self::DoNotRun,
            _ => {
                #[cfg(debug_assertions)]
                unreachable!("Unknown {} value: {value:?}", std::any::type_name::<Self>());
                #[cfg(not(debug_assertions))]
                Self::Unknown(value)
            }
        }
    }
}

impl From<&AzureDevOpsBuildQueueOptions> for String {
    fn from(value: &AzureDevOpsBuildQueueOptions) -> Self {
        match value {
            AzureDevOpsBuildQueueOptions::None => "none",
            AzureDevOpsBuildQueueOptions::DoNotRun => "doNotRun",
            AzureDevOpsBuildQueueOptions::Unknown(value) => value,
        }
        .to_owned()
    }
}

cloud_terrastodon_registry::register_thing!(AzureDevOpsBuildQueueOptions);
cloud_terrastodon_registry::register_arbitrary!(AzureDevOpsBuildQueueOptions);
