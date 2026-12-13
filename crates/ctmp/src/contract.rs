use crate::Output;
use crate::TypeGraph;
use cloud_terrastodon_registry::Effect;
use cloud_terrastodon_registry::RegisteredOperation;
use eyre::Result;
use eyre::ensure;
use facet::Facet;

#[derive(Debug, Clone, PartialEq, Eq, Facet)]
pub struct Contract {
    pub input: String,
    pub output: Output,
    pub effects: Vec<Effect>,
}

impl Contract {
    pub fn linked(types: &mut TypeGraph, operation: &RegisteredOperation) -> Result<Self> {
        let input = types.export(operation.operation_shape())?;
        let result = operation.output_shape();
        let effects = operation.possible_effects()?;
        ensure!(!effects.is_empty(), "operation {input} declares no effects");
        let output = if result.is_type::<()>() {
            Output::Unit
        } else {
            Output::Value(types.export(result)?)
        };
        Ok(Self {
            input,
            output,
            effects,
        })
    }
}
