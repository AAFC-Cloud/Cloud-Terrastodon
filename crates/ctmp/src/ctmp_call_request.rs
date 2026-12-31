use facet::Facet;

#[derive(Debug, Clone, PartialEq, Eq, Facet)]
#[cfg_attr(debug_assertions, facet(deny_unknown_fields))]
pub struct CtmpCallRequest {
    pub command_path: Vec<String>,
    pub arguments_json: String,
    #[facet(default)]
    pub pipeline_input_json: Option<String>,
    pub streaming: bool,
}
cloud_terrastodon_registry::register_thing!(CtmpCallRequest);

use crate::Command;
use crate::ModDescriptor;
use crate::Output;
use crate::type_graph_validator;
use crate::validate_ctmp_payload;
use eyre::Result;
use eyre::ensure;
use eyre::eyre;
impl CtmpCallRequest {
    pub fn validate<'a>(&self, d: &'a ModDescriptor) -> Result<&'a Command> {
        let mut commands = &d.commands;
        let mut leaf = None;
        for part in &self.command_path {
            let node = commands
                .iter()
                .find(|c| c.name == *part)
                .ok_or_else(|| eyre!("unknown command {part}"))?;
            leaf = Some(node);
            commands = &node.children;
        }
        let node = leaf.ok_or_else(|| eyre!("empty CTMP path"))?;
        let contract = node
            .contract
            .as_ref()
            .ok_or_else(|| eyre!("missing contract"))?;
        let valid_output_mode = match &contract.output {
            Output::Unavailable => false,
            Output::Stream(_) => self.streaming,
            Output::Unit | Output::Value(_) => !self.streaming || node.stream_output.is_some(),
        };
        ensure!(valid_output_mode, "invalid CTMP output mode");
        type_graph_validator::validate_ctmp_arguments(
            d,
            &contract.input,
            &node.arguments,
            &self.arguments_json,
        )?;
        if let Some(json) = &self.pipeline_input_json {
            ensure!(node.pipeline_text.is_some(), "unexpected pipeline input");
            validate_ctmp_payload(d, "core::String", json)?;
        }
        Ok(node)
    }
}
