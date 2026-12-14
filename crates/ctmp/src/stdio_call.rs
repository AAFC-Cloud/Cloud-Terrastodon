use eyre::{Result, ensure};
use facet::Facet;
use std::collections::BTreeMap;
/// A single request after the host has checked the linked registration.
/// Arguments travel over the pipe, never in process command lines.
#[derive(Facet)]
pub struct StdioCall {
    pub command: String,
    pub arguments: BTreeMap<String, Vec<String>>,
}

impl StdioCall {
    pub const TRANSPORT: &'static str = "ctmp-vox-audio-v2";
    pub fn argv(mut self, command: &str, spec: Vec<crate::Argument>) -> Result<Vec<String>> {
        ensure!(self.command == command, "unregistered call");
        let mut argv = Vec::new();
        let mut positional = Vec::new();
        for arg in spec {
            let values = self
                .arguments
                .remove(&arg.name)
                .or_else(|| arg.shell_default.map(|value| vec![value]));
            if let Some(values) = values {
                ensure!(!arg.sensitive, "configure credentials in the provider");
                if let Some(flag) = arg.flags.first() {
                    for value in values {
                        if arg.value_type == "bool" && value == "true" {
                            argv.push(flag.clone());
                        } else {
                            argv.push(format!("{flag}={value}"));
                        }
                    }
                } else {
                    positional.extend(values);
                }
            }
        }
        ensure!(self.arguments.is_empty(), "unknown operation arguments");
        if !positional.is_empty() {
            argv.push("--".into());
            argv.extend(positional);
        }

        Ok(argv)
    }
}
