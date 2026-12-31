use cloud_terrastodon_app::CliOutput;
use std::collections::BTreeMap;

/// One lexical layer of owning shell bindings.
#[derive(Default)]
pub struct ShellVariableFrame {
    pub values: BTreeMap<String, CliOutput>,
    pub(crate) generations: BTreeMap<String, u64>,
}
impl Clone for ShellVariableFrame {
    fn clone(&self) -> Self {
        Self {
            generations: self.generations.clone(),
            values: self
                .values
                .iter()
                .map(|(name, value)| (name.clone(), value.clone_value()))
                .collect(),
        }
    }
}
