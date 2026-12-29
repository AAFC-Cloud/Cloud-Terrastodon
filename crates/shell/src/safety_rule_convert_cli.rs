use crate::ShellCommandContextRequirement;
use crate::ShellContextKind;
use crate::ShellRuleExpression;
use crate::StructuredRule;
use crate::StructuredRuleConversion;
use cloud_terrastodon_app::CliOutput;
use eyre::Result;
use eyre::bail;
use facet::Facet;

/// Convert between validated rule source and structured JSON without proposing or enabling a rule.
#[derive(Debug, Facet)]
pub struct SafetyRuleConvertArgs {
    /// Existing source to inspect. Unrecognized source is returned untouched with no structured form.
    #[facet(figue::named)]
    pub source: Option<ShellRuleExpression>,
    /// JSON describing a structured stateless rule to generate.
    #[facet(figue::named)]
    pub structured_json: Option<String>,
}

impl SafetyRuleConvertArgs {
    pub fn conversion(&self) -> Result<StructuredRuleConversion> {
        let source = match (&self.source, &self.structured_json) {
            (Some(source), None) => source.clone(),
            (None, Some(json)) => StructuredRule::from_json(json)?.to_expression()?,
            _ => {
                bail!("Supply exactly one of --source or --structured-json");
            }
        };
        let structured = StructuredRule::from_expression(&source);
        Ok(StructuredRuleConversion { source, structured })
    }

    pub(crate) fn invoke(self) -> Result<CliOutput> {
        Ok(CliOutput::facet_with_text(
            self.conversion()?,
            |result, writer, _| {
                writeln!(writer, "{}", result.source.as_str())?;
                if let Some(structured) = &result.structured {
                    writeln!(writer, "{}", facet_json::to_string(structured)?)?;
                } else {
                    writeln!(writer, "Source-only: not in the lossless structured subset")?;
                }
                Ok(())
            },
        ))
    }
}

cloud_terrastodon_registry::register_thing!(SafetyRuleConvertArgs);
cloud_terrastodon_registry::register_agent_command!(SafetyRuleConvertArgs, effects = []);
crate::register_shell_command_context!(
    SafetyRuleConvertArgs,
    ShellCommandContextRequirement::new::<SafetyRuleConvertArgs>()
        .with_required_contexts(&[
            ShellContextKind::ShellWorkspace,
            ShellContextKind::RuleRefinement
        ])
        .with_rule_management(true),
);
