use crate::AgentShellCommand;
use crate::AsFormat;
use cloud_terrastodon_app::CliOutput;
use eyre::Result;
use eyre::bail;
use facet::Facet;
use std::num::NonZeroU64;

/// Choose how to display the preceding value and optionally set an agent sharing token ceiling.
#[derive(Clone, Debug, Eq, PartialEq, Facet)]
pub struct AsCommand {
    /// Output view format (`json`, `facet`, `text`, `ansi`, `tree`, or `rich`). Omit to keep the default format.
    #[facet(figue::positional)]
    pub format: Option<AsFormat>,
    /// Maximum estimated tokens allowed when sharing this result with an agent model.
    #[facet(figue::named)]
    pub max_tokens: Option<NonZeroU64>,
}

impl AsCommand {
    pub(crate) fn validate(&self) -> Result<()> {
        if self.format.is_none() && self.max_tokens.is_none() {
            bail!("as requires a format (json, facet, text, ansi, tree, or rich) or --max-tokens");
        }
        Ok(())
    }

    pub(crate) fn prepare(&self) -> Result<(&'static AgentShellCommand, String, bool)> {
        self.validate()?;
        let command = AgentShellCommand::for_args(self)?;
        let mut invocation = String::from("as");
        if let Some(format) = self.format {
            invocation.push(' ');
            invocation.push_str(format.as_str());
        }
        if let Some(max_tokens) = self.max_tokens {
            invocation.push_str(" --max-tokens ");
            invocation.push_str(&max_tokens.to_string());
        }
        Ok((command, invocation, false))
    }

    pub(crate) fn invoke(self, input: Option<CliOutput>) -> Result<CliOutput> {
        self.validate()?;
        let Some(mut input) = input else {
            let (command, _, _) = self.prepare()?;
            bail!("{} requires output from a previous command", command.name);
        };
        if let Some(format) = self.format {
            input = input.with_presentation(format.presentation());
        }
        if let Some(max_tokens) = self.max_tokens {
            input = input.with_max_share_tokens(max_tokens.get());
        }
        Ok(input)
    }
}

cloud_terrastodon_registry::register_thing!(AsCommand);
cloud_terrastodon_registry::register_agent_command!(AsCommand, effects = []);

#[cfg(test)]
mod tests {
    use super::AsCommand;
    use crate::AsFormat;
    use crate::ShellCommand;
    use crate::ShellCommandArgs;
    use cloud_terrastodon_app::CliOutput;
    use cloud_terrastodon_app::OutputFormat;
    use eyre::Result;
    use eyre::bail;
    use std::num::NonZeroU64;
    use teamy_cancellation::CancellationToken;

    fn parse(args: &[&str]) -> Result<AsCommand> {
        let config = figue::builder::<ShellCommandArgs>()?
            .cli(|cli| cli.args(args.iter().copied()).strict())
            .build();
        let parsed = figue::Driver::new(config).run().into_result()?.value;
        let Some(ShellCommand::As(command)) = parsed.command else {
            bail!("expected the as command");
        };
        Ok(command)
    }

    #[test]
    fn parses_formats_aliases_and_the_token_ceiling() -> Result<()> {
        assert_eq!(
            parse(&["as", "json"])?,
            AsCommand {
                format: Some(AsFormat::Json),
                max_tokens: None,
            }
        );
        assert_eq!(parse(&["as", "text"])?.format, Some(AsFormat::Text));
        assert_eq!(parse(&["as", "ansi"])?.format, Some(AsFormat::Ansi));
        assert_eq!(
            parse(&["render", "--max-tokens", "100000"])?,
            AsCommand {
                format: None,
                max_tokens: Some(NonZeroU64::new(100_000).unwrap()),
            }
        );
        assert_eq!(
            parse(&["display", "json", "--max-tokens", "20000"])?,
            AsCommand {
                format: Some(AsFormat::Json),
                max_tokens: Some(NonZeroU64::new(20_000).unwrap()),
            }
        );
        assert!(parse(&["as"])?.validate().is_err());
        Ok(())
    }

    #[test]
    fn json_presentation_retains_the_value_and_honors_an_explicit_cli_format() -> Result<()> {
        CancellationToken::new().with_scope(|scope| {
            let input = CliOutput::facet_with_text(vec![1, 2], |_, writer, _| {
                writer.write_all(b"two items")?;
                Ok(())
            });
            let output = AsCommand {
                format: Some(AsFormat::Json),
                max_tokens: None,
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

    #[test]
    fn applies_the_sharing_token_ceiling_to_the_output() -> Result<()> {
        let output = AsCommand {
            format: Some(AsFormat::Text),
            max_tokens: Some(NonZeroU64::new(50_000).unwrap()),
        }
        .invoke(Some(CliOutput::facet("saved result")))?;
        assert_eq!(output.max_share_tokens(), Some(50_000));
        assert_eq!(output.presentation(), Some(AsFormat::Text.presentation()));
        let without = output.without_max_share_tokens();
        assert_eq!(without.max_share_tokens(), None);
        Ok(())
    }

    #[test]
    fn as_text_strips_ansi_while_as_ansi_preserves_escape_sequences() -> Result<()> {
        CancellationToken::new().with_scope(|scope| {
            let styled =
                "\x1b[31merror\x1b[0m \x1b]8;;https://example.test\x1b\\link\x1b]8;;\x1b\\";
            let input = CliOutput::facet_with_text(styled.to_owned(), |text, writer, _| {
                writer.write_all(text.as_bytes())?;
                Ok(())
            });
            let plain = AsCommand {
                format: Some(AsFormat::Text),
                max_tokens: None,
            }
            .invoke(Some(input.clone_value()))?;
            let plain_rendered = plain.render(None, false, &scope)?.unwrap();
            assert!(!plain_rendered.contains('\x1b'), "{plain_rendered:?}");
            assert!(plain_rendered.contains("error"), "{plain_rendered:?}");
            assert!(plain_rendered.contains("link"), "{plain_rendered:?}");

            let ansi = AsCommand {
                format: Some(AsFormat::Ansi),
                max_tokens: None,
            }
            .invoke(Some(input))?;
            let ansi_rendered = ansi.render(None, false, &scope)?.unwrap();
            assert_eq!(ansi_rendered, styled);
            Ok(())
        })
    }
}
