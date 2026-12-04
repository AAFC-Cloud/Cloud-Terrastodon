use arbitrary::Arbitrary;
use facet::Facet;

/// The outcome of a service build request validation.
/// [Azure DevOps Builds List 7.1](https://learn.microsoft.com/en-us/rest/api/azure/devops/build/builds/list?view=azure-devops-rest-7.1#validationresult)
#[derive(Debug, Clone, PartialEq, Eq, Arbitrary, Facet)]
#[facet(proxy = String)]
#[repr(C)]
pub enum AzureDevOpsBuildValidationResult {
    Ok,
    Warning,
    Error,
    #[arbitrary(skip)]
    Unknown(String),
}

impl From<String> for AzureDevOpsBuildValidationResult {
    fn from(value: String) -> Self {
        match value.as_str() {
            "ok" => Self::Ok,
            "warning" => Self::Warning,
            "error" => Self::Error,
            _ => {
                #[cfg(debug_assertions)]
                unreachable!("Unknown {} value: {value:?}", std::any::type_name::<Self>());
                #[cfg(not(debug_assertions))]
                Self::Unknown(value)
            }
        }
    }
}

impl From<&AzureDevOpsBuildValidationResult> for String {
    fn from(value: &AzureDevOpsBuildValidationResult) -> Self {
        match value {
            AzureDevOpsBuildValidationResult::Ok => "ok",
            AzureDevOpsBuildValidationResult::Warning => "warning",
            AzureDevOpsBuildValidationResult::Error => "error",
            AzureDevOpsBuildValidationResult::Unknown(value) => value,
        }
        .to_owned()
    }
}

cloud_terrastodon_registry::register_thing!(AzureDevOpsBuildValidationResult);
cloud_terrastodon_registry::register_arbitrary!(AzureDevOpsBuildValidationResult);
