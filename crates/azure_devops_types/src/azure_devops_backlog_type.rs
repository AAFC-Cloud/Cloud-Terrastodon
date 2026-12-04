use arbitrary::Arbitrary;
use facet::Facet;

/// [Category of a backlog level](https://learn.microsoft.com/en-us/rest/api/azure/devops/work/backlogs/list?view=azure-devops-rest-7.1#backlogtype).
#[derive(Debug, Arbitrary, Facet)]
#[facet(proxy = String)]
#[repr(C)]
pub enum AzureDevOpsBacklogType {
    Portfolio,
    Requirement,
    Task,
    #[arbitrary(skip)]
    Unknown(String),
}

impl From<String> for AzureDevOpsBacklogType {
    fn from(value: String) -> Self {
        match value.as_str() {
            "portfolio" => Self::Portfolio,
            "requirement" => Self::Requirement,
            "task" => Self::Task,
            _ => {
                #[cfg(debug_assertions)]
                unreachable!("Unknown {}: {value:?}", std::any::type_name::<Self>());
                #[cfg(not(debug_assertions))]
                Self::Unknown(value)
            }
        }
    }
}

impl From<&AzureDevOpsBacklogType> for String {
    fn from(value: &AzureDevOpsBacklogType) -> Self {
        match value {
            AzureDevOpsBacklogType::Portfolio => "portfolio",
            AzureDevOpsBacklogType::Requirement => "requirement",
            AzureDevOpsBacklogType::Task => "task",
            AzureDevOpsBacklogType::Unknown(value) => value,
        }
        .to_owned()
    }
}
