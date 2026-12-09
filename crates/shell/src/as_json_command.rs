use facet::Facet;

#[derive(Clone, Facet)]
pub struct AsJsonCommand {}

cloud_terrastodon_registry::register_agent_command!(
    AsJsonCommand,
    ask_by_default: false,
    effects = [],
);

#[cfg(test)]
mod tests {
    use super::AsJsonCommand;
    use crate::as_command::AsCommand;
    use crate::as_command::AsSubcommand;
    use cloud_terrastodon_app::CliOutput;
    use cloud_terrastodon_app::OutputFormat;
    use eyre::Result;
    use teamy_cancellation::CancellationToken;

    #[test]
    fn json_presentation_retains_the_value_and_honors_an_explicit_cli_format() -> Result<()> {
        CancellationToken::new().with_scope(|scope| {
            let input = CliOutput::facet_with_text(vec![1, 2], |_, writer, _| {
                writer.write_all(b"two items")?;
                Ok(())
            });
            let output = AsCommand {
                command: AsSubcommand::Json(AsJsonCommand {}),
            }
            .invoke(Some(input))?;
            assert_eq!(output.peek_facet().unwrap().get::<Vec<i32>>()?, &[1, 2]);
            assert_eq!(
                output
                    .render(Some(OutputFormat::Text), true, &scope)?
                    .as_deref(),
                Some("two items")
            );
            let mut json = Vec::new();
            output
                .clone_value()
                .write_to(None, true, &mut json, &scope)?;
            assert_eq!(facet_json::from_slice::<Vec<i32>>(&json)?, vec![1, 2]);
            Ok(())
        })
    }
}
