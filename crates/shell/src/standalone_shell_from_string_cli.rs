use crate::AgentShellCommand;
use crate::shell_decoded_value::ShellDecodedValue;
use crate::shell_pipeline_shape::ShellPipelineShape;
use cloud_terrastodon_app::CliOutput;
use cloud_terrastodon_registry::RegisteredShape;
use cloud_terrastodon_registry::Thing;
use cloud_terrastodon_registry::known_thing_for_shape;
use eyre::OptionExt;
use eyre::Result;
use eyre::WrapErr;
use eyre::ensure;
use eyre::eyre;
use facet::Def;
use facet::Facet;
use facet::ScalarType;
use facet_reflect::Peek;
use facet_value::peek_to_value;
use std::borrow::Cow;
use teamy_cancellation::CancellationScope;

/// Parse text using a registered type's reflected string parser.
#[derive(Facet)]
pub struct StandaloneShellFromStringArgs {
    /// The literal word `as` before the target type.
    #[facet(figue::positional, figue::label = "as")]
    pub as_keyword: String,
    /// An unambiguous short type name or its fully qualified registered name.
    #[facet(figue::positional)]
    pub target: RegisteredShape,
}

impl StandaloneShellFromStringArgs {
    fn target(&self) -> Result<&'static Thing> {
        ensure!(
            self.as_keyword == "as",
            "use `from string as <registered-type>`"
        );
        let target = known_thing_for_shape(self.target.shape())
            .filter(|thing| thing.can_build_shared())
            .ok_or_else(|| {
                eyre!(
                    "{} is not registered as a shareable Facet value",
                    self.target
                )
            })?;
        ensure!(
            target.shape.vtable.has_parse(),
            "{target} does not support parsing from a string"
        );
        Ok(target)
    }

    pub(crate) fn static_output_shape(&self) -> Result<ShellPipelineShape> {
        Ok(ShellPipelineShape::reflected(self.target()?.shape))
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
        let input = input.ok_or_eyre("from string requires output from a previous command")?;
        let decoded = {
            let value = input
                .peek_facet()
                .ok_or_eyre("from string requires a text value")?;
            let text = Self::text(value.innermost_peek())?;
            target
                .build_shared_with(|partial| Ok(partial.parse_from_str(&text)?))
                .wrap_err_with(|| format!("parsing text as {target}"))?
        };
        scope.bail_if_cancelled()?;
        input.project_facet_output(CliOutput::new(ShellDecodedValue(decoded)))
    }

    fn text<'a>(value: Peek<'a, 'static>) -> Result<Cow<'a, str>> {
        if let Some(text) = value
            .as_str()
            .or_else(|| value.into_dynamic_value().ok()?.as_str())
        {
            return Ok(Cow::Borrowed(text));
        }
        let shape = value.shape();
        let string_proxy = shape.effective_proxy(None).is_some_and(|proxy| {
            matches!(
                proxy.shape.scalar_type(),
                Some(ScalarType::Str | ScalarType::String | ScalarType::CowStr)
            )
        });
        ensure!(
            matches!(shape.def, Def::Scalar) || string_proxy,
            "from string requires a text value, found {}",
            shape.type_name()
        );
        // Some Facet scalars, including url::Url, serialize as plain text.
        let encoded = peek_to_value(value).wrap_err("reading the scalar's text representation")?;
        let text = encoded.as_string().ok_or_else(|| {
            eyre!(
                "from string requires a text value, found {}",
                shape.type_name()
            )
        })?;
        Ok(Cow::Owned(text.as_str().to_owned()))
    }
}

cloud_terrastodon_registry::register_agent_command!(
    StandaloneShellFromStringArgs,
    ask_by_default: false,
    effects = [],
);

#[cfg(test)]
mod tests {
    use super::*;
    use crate::CloudTerrastodonShellExpression;
    use crate::ShellVariables;
    use cloud_terrastodon_azure_devops_types::AzureDevOpsWorkItemUrl;
    use teamy_cancellation::CancellationToken;

    #[test]
    fn parses_plain_text_to_a_validated_work_item_url() -> Result<()> {
        let url = "https://dev.azure.com/example/Example/_apis/wit/workItems/123?api-version=7.1";
        let mut expression: CloudTerrastodonShellExpression =
            format!("echo '{url}' | from string as AzureDevOpsWorkItemUrl | select org_id | shape")
                .parse()?;
        assert!(
            expression
                .prepare_shape_inspection(&ShellVariables::default())?
                .is_some()
        );

        let parse = || StandaloneShellFromStringArgs {
            as_keyword: "as".into(),
            target: RegisteredShape::from_shape(AzureDevOpsWorkItemUrl::SHAPE),
        };
        CancellationToken::new().with_scope(|scope| {
            let parsed = parse().invoke(Some(CliOutput::facet(url.to_owned())), &scope)?;
            let parsed = parsed
                .peek_facet()
                .unwrap()
                .get::<AzureDevOpsWorkItemUrl>()?;
            assert_eq!(*parsed, url.parse()?);
            let invalid = CliOutput::facet("https://example.invalid".to_owned());
            assert!(parse().invoke(Some(invalid), &scope).is_err());
            Ok(())
        })
    }
}
