use crate::Effect;
use crate::FunctionDescriptor;
use crate::FunctionKind;
use crate::FunctionTraitContract;
use crate::PureFunction;
use crate::ReceiverMode;
use crate::RegisteredShape;
use crate::describe_shape;
use facet::Facet;

/// An owned, serializable description of an operation registration.
///
/// Capturing this metadata never invokes the operation, constructs its input,
/// or resolves credentials. Effects are declarations to audit, rather than
/// proof that an implementation has no other side effects. Empty effects are
/// valid for pure constructors, conversions, and projections.
#[derive(Debug, Clone, Facet)]
pub struct RegistryFunctionEntry {
    pub input: String,
    pub output: String,
    pub input_type: RegisteredShape,
    pub output_type: RegisteredShape,
    pub kind: FunctionKind,
    pub effects: Vec<Effect>,
    pub receiver_mode: ReceiverMode,
    pub label: String,
    /// The label uniquely identifies this pure shared borrow on its input.
    pub callable: bool,
    pub trait_contract: FunctionTraitContract,
    pub registration_file: String,
    pub registration_line: u32,
}

impl From<&FunctionDescriptor> for RegistryFunctionEntry {
    fn from(function: &FunctionDescriptor) -> Self {
        Self {
            input: describe_shape(function.input_shape),
            output: describe_shape(function.output_shape),
            input_type: RegisteredShape::from_shape(function.input_shape),
            output_type: RegisteredShape::from_shape(function.output_shape),
            kind: function.kind,
            effects: function.effects().to_vec(),
            receiver_mode: function.receiver_mode,
            label: function.label.to_owned(),
            callable: PureFunction::methods(function.input_shape)
                .iter()
                .any(|method| std::ptr::eq(method.descriptor(), function))
                && PureFunction::resolve_method(function.input_shape, function.label).is_ok(),
            trait_contract: function.trait_contract,
            registration_file: function.registration_site.file.to_owned(),
            registration_line: function.registration_site.line,
        }
    }
}
