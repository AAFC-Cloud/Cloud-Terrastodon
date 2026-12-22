use crate::ContractRegistration;
use crate::FunctionTraitContract;
use crate::RegisteredShape;
use crate::RegistryFunctionEntry;
use facet::Facet;

/// A linked trait implementation or typed registration on a particular type.
/// Only explicitly registered contracts are visible to reflection.
#[derive(Debug, Clone, Facet)]
pub struct RegistryTypeContract {
    pub name: String,
    /// A function contract has a label and a counterpart in its signature.
    pub function: Option<String>,
    pub related_type: Option<RegisteredShape>,
    pub related_name: Option<String>,
    pub registration: String,
}

impl RegistryTypeContract {
    pub(crate) fn for_function(
        owner: RegisteredShape,
        function: &RegistryFunctionEntry,
    ) -> Option<Self> {
        let (subject, related) = match function.trait_contract {
            FunctionTraitContract::Inherent => return None,
            // From<T>, TryFrom<T> and Arbitrary are implemented on the produced value.
            FunctionTraitContract::From
            | FunctionTraitContract::TryFrom
            | FunctionTraitContract::Arbitrary => (function.output_type, function.input_type),
            FunctionTraitContract::ExecutableRequest | FunctionTraitContract::Other(_) => {
                (function.input_type, function.output_type)
            }
        };
        (subject == owner).then(|| Self {
            name: function.trait_contract.to_string(),
            function: Some(function.label.clone()),
            related_type: Some(related),
            related_name: Some(related.shape().type_name().to_string()),
            registration: format!(
                "{}:{}",
                function.registration_file, function.registration_line
            ),
        })
    }
}

impl From<&ContractRegistration> for RegistryTypeContract {
    fn from(contract: &ContractRegistration) -> Self {
        Self {
            name: contract.payload_type().to_owned(),
            function: None,
            related_type: None,
            related_name: None,
            registration: contract.registration_site.to_string(),
        }
    }
}
