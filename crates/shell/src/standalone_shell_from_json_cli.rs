use crate::AgentShellCommand;
use crate::shell_decoded_value::ShellDecodedValue;
use crate::shell_pipeline_shape::ShellPipelineShape;
use cloud_terrastodon_app::CliOutput;
use cloud_terrastodon_registry::RegisteredShape;
use cloud_terrastodon_registry::Thing;
use cloud_terrastodon_registry::known_thing_for_shape;
use eyre::Result;
use eyre::WrapErr;
use eyre::bail;
use eyre::eyre;
use facet::Facet;
use facet::ScalarType;
use facet_reflect::Peek;
use facet_value::Value;
use std::borrow::Cow;
use teamy_cancellation::CancellableWriter;
use teamy_cancellation::CancellationScope;

/// Decode JSON into a structured value. Use `from json as <type>` for a registered Facet type.
#[derive(Facet)]
pub struct StandaloneShellFromJsonArgs {
    /// The literal word `as` when specifying a type.
    #[facet(figue::positional)]
    pub as_keyword: Option<String>,
    /// An unambiguous short type name or its fully qualified registered name.
    #[facet(figue::positional)]
    pub target: Option<RegisteredShape>,
}

impl StandaloneShellFromJsonArgs {
    fn target(&self) -> Result<Option<&'static Thing>> {
        match (self.as_keyword.as_deref(), self.target) {
            (None, None) => Ok(None),
            (Some("as"), Some(target)) => known_thing_for_shape(target.shape())
                .filter(|thing| thing.can_build_shared())
                .map(Some)
                .ok_or_else(|| eyre!("{target} is not registered as a shareable Facet value")),
            _ => {
                bail!("use `from json` or `from json as <registered-type>`");
            }
        }
    }

    pub(crate) fn static_output_shape(&self) -> Result<ShellPipelineShape> {
        let shape = self.target()?.map_or(Value::SHAPE, |thing| thing.shape);
        Ok(ShellPipelineShape::reflected(shape))
    }

    pub(crate) fn prepare(&self) -> Result<(&'static AgentShellCommand, String, bool)> {
        self.target()?;
        let command = AgentShellCommand::for_args(self)?;
        Ok((command, command.name.clone(), false))
    }

    pub(crate) fn invoke(
        self,
        input: Option<CliOutput>,
        scope: &CancellationScope,
    ) -> Result<CliOutput> {
        let target = self.target()?;
        let Some(input) = input else {
            bail!("from json requires output from a previous command");
        };
        let Some(value) = input.peek_facet() else {
            bail!("from json requires a structured value or JSON text");
        };
        let json = Self::json_input(value, target, scope)?;
        scope.bail_if_cancelled()?;
        let output = if let Some(target) = target {
            let decoded = target
                .build_shared_with(|partial| Ok(facet_json::from_slice_into(&json, partial)?))
                .wrap_err_with(|| format!("decoding JSON as {target}"))?;
            CliOutput::new(ShellDecodedValue(decoded))
        } else {
            let decoded = facet_json::from_slice::<Value>(&json).wrap_err("decoding JSON")?;
            CliOutput::facet(decoded)
        };
        scope.bail_if_cancelled()?;
        input.project_facet_output(output)
    }

    fn json_input<'a>(
        value: Peek<'a, 'static>,
        target: Option<&Thing>,
        scope: &CancellationScope,
    ) -> Result<Cow<'a, [u8]>> {
        let text = value
            .as_str()
            .or_else(|| value.into_dynamic_value().ok()?.as_str());
        if let Some(text) = text {
            // A text scalar can be supplied directly to a string-shaped target. Let
            // Facet's normal JSON proxies validate IDs and other domain values.
            let string_target = target.is_some_and(|target| {
                let shape = target
                    .shape
                    .effective_proxy(Some("json"))
                    .map_or(target.shape, |proxy| proxy.shape);
                matches!(
                    shape.scalar_type(),
                    Some(ScalarType::Str | ScalarType::String | ScalarType::CowStr)
                )
            });
            if !string_target || text.trim_start().starts_with(['"', '[', '{']) {
                return Ok(Cow::Borrowed(text.as_bytes()));
            }
        }
        let mut bytes = Vec::new();
        facet_json::peek_to_writer_std(CancellableWriter::new(&mut bytes, scope), value)
            .wrap_err("serializing the preceding value as JSON")?;
        Ok(Cow::Owned(bytes))
    }
}

cloud_terrastodon_registry::register_agent_command!(
    StandaloneShellFromJsonArgs,
    ask_by_default: false,
    effects = [],
);

#[cfg(test)]
mod tests {
    use super::*;
    use crate::CloudTerrastodonShellExpression;
    use crate::ShellVariables;
    use cloud_terrastodon_azure::AzureTenantId;
    use teamy_cancellation::CancellationToken;

    #[test]
    fn decodes_registered_tenant_identity_and_retains_its_concrete_type() -> Result<()> {
        let id = "00000000-0000-0000-0000-000000000001";
        let expression: CloudTerrastodonShellExpression =
            format!("echo {id} | from json as AzureTenantId").parse()?;
        let review = expression.review_read_only()?;
        assert_eq!(review[1].command, "from json");

        let mut describe: CloudTerrastodonShellExpression =
            format!("echo {id} | from json as AzureTenantId | shape").parse()?;
        assert!(
            describe
                .prepare_shape_inspection(&ShellVariables::default())?
                .is_some()
        );

        let input = |id: &str| CliOutput::facet(id.to_owned());
        let args = || StandaloneShellFromJsonArgs {
            as_keyword: Some("as".to_owned()),
            target: Some(RegisteredShape::from_shape(AzureTenantId::SHAPE)),
        };
        CancellationToken::new().with_scope(|scope| {
            let output = args().invoke(Some(input(id)), &scope)?;
            assert_eq!(
                output.peek_facet().unwrap().get::<AzureTenantId>()?,
                &id.parse::<AzureTenantId>()?
            );
            assert!(args().invoke(Some(input("not-a-uuid")), &scope).is_err());
            Ok(())
        })
    }

    #[test]
    fn decodes_json_text_into_a_pipeline_record_without_a_target_type() -> Result<()> {
        let source = r#"{"name":"example","count":2}"#;
        let expression: CloudTerrastodonShellExpression =
            format!("echo '{source}' | from json").parse()?;
        assert_eq!(expression.review_read_only()?[1].command, "from json");

        CancellationToken::new().with_scope(|scope| {
            let output = StandaloneShellFromJsonArgs {
                as_keyword: None,
                target: None,
            }
            .invoke(Some(CliOutput::facet(source.to_owned())), &scope)?;
            let value = output.peek_facet().unwrap().get::<Value>()?;
            assert_eq!(
                value.as_object().unwrap()["name"]
                    .as_string()
                    .unwrap()
                    .as_str(),
                "example"
            );
            Ok(())
        })
    }
}
