use crate::AgentShellCommand;
use crate::shell_list_view::ShellListView;
use cloud_terrastodon_app::CliOutput;
use eyre::Result;
use eyre::eyre;
use facet::Facet;
use facet_value::peek_to_value;
use teamy_cancellation::CancellationScope;

/// Expose a singleton's item or splice one layer of nested lists.
#[derive(Facet)]
pub struct StandaloneShellFlattenArgs {}

impl StandaloneShellFlattenArgs {
    pub(crate) fn prepare(&self) -> Result<(&'static AgentShellCommand, String, bool)> {
        let command = AgentShellCommand::for_args(self)?;
        Ok((command, command.name.clone(), false))
    }

    pub(crate) fn invoke(
        self,
        input: Option<CliOutput>,
        scope: &CancellationScope,
    ) -> Result<CliOutput> {
        let input =
            input.ok_or_else(|| eyre!("flatten requires a list from a previous command"))?;
        if input
            .peek_facet_rows()
            .and_then(ShellListView::new)
            .is_some_and(|rows| rows.len() == 1)
        {
            return input.view_facet_rows(|value| ShellListView::new(value)?.get(0));
        }
        Self::flatten_lists(input.view_facet_rows(|value| Some(value))?, false, scope)
    }

    pub(crate) fn flatten_lists(
        input: CliOutput,
        recursive: bool,
        scope: &CancellationScope,
    ) -> Result<CliOutput> {
        let rows = input
            .peek_facet()
            .and_then(ShellListView::new)
            .ok_or_else(|| eyre!("flatten requires a list output"))?;
        if !recursive && rows.len() == 1 && rows.get(0).and_then(ShellListView::new).is_some() {
            return input.view_facet(|value| ShellListView::new(value)?.get(0));
        }

        // A flat collection can keep its original typed representation.
        let mut nested = false;
        for row in rows.iter() {
            scope.bail_if_cancelled()?;
            if ShellListView::new(row?).is_some() {
                nested = true;
                break;
            }
        }
        if !nested {
            return Ok(input);
        }

        input.project_facet(|value| {
            let rows =
                ShellListView::new(value).ok_or_else(|| eyre!("flatten requires a list output"))?;
            let mut output = Vec::with_capacity(rows.len());
            let mut pending = vec![rows.iter()];
            while let Some(items) = pending.last_mut() {
                let Some(item) = items.next().transpose()? else {
                    pending.pop();
                    continue;
                };
                scope.bail_if_cancelled()?;
                if (recursive || pending.len() == 1)
                    && let Some(list) = ShellListView::new(item)
                {
                    pending.push(list.iter());
                } else {
                    output.push(peek_to_value(item)?);
                }
            }
            Ok(output)
        })
    }
}

cloud_terrastodon_registry::register_agent_command!(StandaloneShellFlattenArgs, ask_by_default: false, effects = []);

#[cfg(test)]
mod tests {
    use super::*;
    use cloud_terrastodon_app::OutputFormat;
    use facet_value::Value;
    use teamy_cancellation::CancellationToken;

    #[test]
    fn preserves_the_only_items_type() -> Result<()> {
        #[derive(Facet)]
        struct Row {
            name: &'static str,
        }

        CancellationToken::new().with_scope(|scope| {
            let input = CliOutput::facet(vec![Row { name: "one" }]);
            let output = StandaloneShellFlattenArgs {}.invoke(Some(input), &scope)?;
            assert_eq!(output.peek_facet().unwrap().get::<Row>()?.name, "one");
            Ok(())
        })
    }

    #[test]
    fn splices_lists_in_order_at_the_requested_depth() -> Result<()> {
        CancellationToken::new().with_scope(|scope| {
            let input = || facet_json::from_str::<Value>("[[1], [[2]], 3]").map(CliOutput::facet);
            for (recursive, expected) in [(false, "[1, [2], 3]"), (true, "[1, 2, 3]")] {
                let output =
                    StandaloneShellFlattenArgs::flatten_lists(input()?, recursive, &scope)?;
                let json = output
                    .render(Some(OutputFormat::Json), false, &scope)?
                    .unwrap();
                assert_eq!(
                    facet_json::from_str::<Value>(&json)?,
                    facet_json::from_str::<Value>(expected)?
                );
            }
            Ok(())
        })
    }
}
