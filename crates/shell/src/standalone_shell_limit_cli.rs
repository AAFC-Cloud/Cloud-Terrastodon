use cloud_terrastodon_app::CliOutput;
use eyre::Result;
use eyre::WrapErr;
use eyre::bail;
use eyre::ensure;
use facet::Facet;
use facet_value::peek_to_value;
use std::num::NonZeroUsize;
use teamy_cancellation::CancellationScope;

#[derive(Facet)]
pub struct StandaloneShellLimitArgs {
    /// Maximum number of rows to return from the start of the collection.
    #[facet(figue::positional)]
    pub count: NonZeroUsize,
}

impl StandaloneShellLimitArgs {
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
        input.project_facet(|value| {
            let rows = value
                .innermost_peek()
                .into_list_like()
                .wrap_err("top and limit require a list output")?;
            rows.iter()
                .take(self.count.get())
                .map(|row| {
                    scope.bail_if_cancelled()?;
                    peek_to_value(row).wrap_err("reading a row for the shell pipeline")
                })
                .collect::<Result<Vec<_>>>()
        })
    }
}

cloud_terrastodon_registry::register_agent_command!(StandaloneShellLimitArgs, configurable: false);

#[cfg(test)]
mod tests {
    use super::*;
    use facet_value::Value;
    use teamy_cancellation::CancellationToken;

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
