use crate::AgentShellCommand;
use crate::ShellEntraGroupSummary;
use cloud_terrastodon_app::CliOutput;
use cloud_terrastodon_azure::EntraGroup;
use eyre::Result;
use eyre::WrapErr;
use eyre::bail;
use eyre::ensure;
use facet::Facet;
use facet_reflect::Peek;
use facet_value::Value;
use facet_value::peek_to_value;
use std::num::NonZeroUsize;
use std::sync::Arc;
use teamy_cancellation::CancellationScope;

#[derive(Facet)]
pub struct StandaloneShellLimitArgs {
    /// Maximum number of rows to return from the start of the collection, defaulting to one.
    #[facet(figue::positional, default = NonZeroUsize::MIN)]
    pub count: NonZeroUsize,
}

impl StandaloneShellLimitArgs {
    pub(crate) fn prepare(&self) -> Result<(&'static AgentShellCommand, String, bool)> {
        self.validate()?;
        let command = AgentShellCommand::for_args(self)?;
        Ok((command, format!("{} {}", command.name, self.count), false))
    }

    pub(crate) fn validate(&self) -> Result<()> {
        const MAX_ROW_LIMIT: usize = 25;
        ensure!(
            self.count.get() <= MAX_ROW_LIMIT,
            "top and limit support at most {MAX_ROW_LIMIT} rows"
        );
        Ok(())
    }

    pub fn invoke(self, input: Option<CliOutput>, scope: &CancellationScope) -> Result<CliOutput> {
        self.validate()?;
        let Some(input) = input else {
            bail!("top and limit require input from a previous command");
        };
        let count = self.count.get();
        if input
            .peek_facet_rows()
            .and_then(|rows| Self::entra_group_prefix(rows, count))
            .is_some()
        {
            scope.bail_if_cancelled()?;
            return input.view_facet_rows(move |rows| Self::entra_group_prefix(rows, count));
        }
        input.project_facet_rows(|value| {
            let value = value.innermost_peek();
            // Selecting a field materializes its value. An array field remains
            // valid input to limit even though its shape is now dynamic.
            if let Ok(value) = value.get::<Value>()
                && let Some(rows) = value.as_array()
            {
                return rows
                    .iter()
                    .take(count)
                    .map(|row| {
                        scope.bail_if_cancelled()?;
                        Ok(row.clone())
                    })
                    .collect::<Result<Vec<_>>>();
            }
            let rows = value
                .into_list_like()
                .wrap_err("top and limit require a list output")?;
            rows.iter()
                .take(count)
                .map(|row| {
                    scope.bail_if_cancelled()?;
                    peek_to_value(row).wrap_err("reading a row for the shell pipeline")
                })
                .collect::<Result<Vec<_>>>()
        })
    }

    // Borrow a typed prefix for results with an Entra group renderer. The Arc
    // rows and their original Facet shapes remain available to later stages.
    fn entra_group_prefix<'a>(value: Peek<'a, 'static>, count: usize) -> Option<Peek<'a, 'static>> {
        let value = value.innermost_peek();
        Self::prefix::<Arc<EntraGroup>>(value, count)
            .or_else(|| Self::prefix::<EntraGroup>(value, count))
            .or_else(|| Self::prefix::<Arc<ShellEntraGroupSummary>>(value, count))
            .or_else(|| Self::prefix::<ShellEntraGroupSummary>(value, count))
    }

    fn prefix<'a, T: Facet<'static>>(
        value: Peek<'a, 'static>,
        count: usize,
    ) -> Option<Peek<'a, 'static>> {
        let rows = value
            .get::<[T]>()
            .ok()
            .or_else(|| value.get::<Vec<T>>().ok().map(Vec::as_slice))?;
        Some(Peek::new(&rows[..rows.len().min(count)]))
    }
}

cloud_terrastodon_registry::register_agent_command!(StandaloneShellLimitArgs, ask_by_default: false, effects = []);

#[cfg(test)]
mod tests {
    use super::*;
    use cloud_terrastodon_app::OutputFormat;
    use teamy_cancellation::CancellationToken;

    #[test]
    fn limits_declared_rows_without_changing_the_full_output() -> Result<()> {
        #[derive(Clone, Facet)]
        struct Catalogue {
            accounts: [&'static str; 3],
            defaults: [&'static str; 1],
        }

        CancellationToken::new().with_scope(|scope| {
            let catalogue = Catalogue {
                accounts: ["first", "second", "third"],
                defaults: ["default"],
            };
            let output = CliOutput::facet_with_pipeline_rows(catalogue.clone(), |catalogue| {
                &catalogue.accounts
            });
            assert_eq!(
                output.peek_facet().unwrap().get::<Catalogue>()?.defaults,
                ["default"],
            );
            assert_eq!(
                output.render(Some(OutputFormat::Json), false, &scope)?,
                CliOutput::facet(catalogue).render(Some(OutputFormat::Json), false, &scope)?,
            );

            let limited = StandaloneShellLimitArgs {
                count: "2".parse()?,
            }
            .invoke(Some(output), &scope)?;
            let rows = limited.peek_facet().unwrap().get::<Vec<Value>>()?;
            assert_eq!(rows, &[Value::from("first"), Value::from("second")]);
            Ok(())
        })
    }

    #[test]
    fn limits_list_output_and_rejects_scalar_output() -> Result<()> {
        CancellationToken::new().with_scope(|scope| {
            let count = "2".parse()?;
            let output = StandaloneShellLimitArgs { count }
                .invoke(Some(CliOutput::facet(["first", "second", "third"])), &scope)?;
            let rows = output.peek_facet().unwrap().get::<Vec<Value>>()?;
            assert_eq!(rows, &[Value::from("first"), Value::from("second")]);

            let output = StandaloneShellLimitArgs {
                count: "1".parse()?,
            }
            .invoke(Some(output), &scope)?;
            let rows = output.peek_facet().unwrap().get::<Vec<Value>>()?;
            assert_eq!(rows, &[Value::from("first")]);

            let error = StandaloneShellLimitArgs { count }
                .invoke(None, &scope)
                .unwrap_err();
            assert!(
                error
                    .to_string()
                    .contains("require input from a previous command")
            );

            let error = StandaloneShellLimitArgs { count }
                .invoke(Some(CliOutput::facet("one value")), &scope)
                .unwrap_err();
            assert!(error.to_string().contains("require a list output"));
            Ok(())
        })
    }
}
