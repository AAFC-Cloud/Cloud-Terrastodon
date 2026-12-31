use crate::shell_list_view::ShellListView;
use crate::shell_projection::ShellProjection;
use cloud_terrastodon_app::CliOutput;
use cloud_terrastodon_app::CliOutputValue;
use cloud_terrastodon_app::OutputFormat;
use cloud_terrastodon_app::output::CommandError;
use cloud_terrastodon_app::write_facet;
use eyre::Result;
use eyre::WrapErr;
use eyre::ensure;
use eyre::eyre;
use facet::Shape;
use facet_reflect::Peek;
use facet_value::Value;
use facet_value::peek_to_value;
use std::io::Write;
use std::sync::Arc;
use teamy_cancellation::CancellationScope;

/// A subset or permutation of an immutable list. Keep the ordinary materialized
/// output for rendering and the exact selected rows for typed method receivers.
/// The source stays private so an index can never expose a filtered-out row.
pub(crate) struct ShellRowSelection {
    source: CliOutput,
    positions: Vec<usize>,
    rows: Arc<Vec<Value>>,
    pub item: &'static Shape,
}

impl ShellRowSelection {
    pub(crate) fn project(
        input: CliOutput,
        scope: &CancellationScope,
        select: impl FnOnce(Peek<'_, 'static>) -> Result<(Vec<usize>, Vec<Value>)>,
    ) -> Result<CliOutput> {
        let value = input
            .peek_facet_rows()
            .ok_or_else(|| eyre!("expected a list"))?;
        let (mut positions, rows) = select(value)?;
        ensure!(
            positions.len() == rows.len(),
            "each selected row needs one source index"
        );
        if let Some(projection) = input.renderer::<ShellProjection>() {
            let output = projection.reorder(positions, rows, scope)?;
            return input.project_facet_output(output);
        }
        let (source, item) = if let Some(previous) = input.renderer::<Self>() {
            // Flatten the mapping, retaining only the original source and the
            // latest selection even after a long series of filters and sorts.
            for index in &mut positions {
                scope.bail_if_cancelled()?;
                *index = previous.position(*index)?;
            }
            (previous.source.clone_value(), previous.item)
        } else if input.live_handle().is_none()
            && let Ok(list) = value.innermost_peek().into_list_like()
            && !list.def().t().is_type::<Value>()
        {
            for &index in &positions {
                scope.bail_if_cancelled()?;
                ensure!(index < list.len(), "invalid source row");
            }
            (input.clone_value(), list.def().t())
        } else {
            return input.project_facet_rows(|_| Ok(rows));
        };
        input.project_facet_output(CliOutput::new(Self {
            source,
            positions,
            rows: Arc::new(rows),
            item,
        }))
    }

    pub(crate) fn range(
        input: CliOutput,
        range: impl FnOnce(usize) -> std::ops::Range<usize>,
        scope: &CancellationScope,
    ) -> Result<CliOutput> {
        Self::project(input, scope, |value| {
            let rows = ShellListView::new(value).ok_or_else(|| eyre!("expected a list"))?;
            let positions = range(rows.len());
            let mut selected = Vec::with_capacity(positions.len());
            for index in positions.clone() {
                scope.bail_if_cancelled()?;
                let row = rows
                    .get(index)
                    .ok_or_else(|| eyre!("cannot read list row {}", index + 1))?;
                selected.push(match row.get::<Value>() {
                    Ok(dynamic) => dynamic.clone(),
                    Err(_) => {
                        peek_to_value(row).wrap_err("reading a row for the shell pipeline")?
                    }
                });
            }
            Ok((positions.collect(), selected))
        })
    }

    fn position(&self, index: usize) -> Result<usize> {
        self.positions
            .get(index)
            .copied()
            .ok_or_else(|| eyre!("no selected row at index {index}"))
    }

    pub(crate) fn peek(&self, index: usize) -> Option<Peek<'_, 'static>> {
        ShellListView::new(self.source.peek_facet_rows()?)?.get(*self.positions.get(index)?)
    }

    /// Use the selection's disclosure restrictions and receipt even when the
    /// original list is less restricted (for example after a hidden predicate).
    pub(crate) fn view(input: CliOutput, index: usize) -> Result<CliOutput> {
        let selected = input
            .renderer::<Self>()
            .ok_or_else(|| eyre!("expected a selection"))?;
        let position = selected.position(index)?;
        let row = selected
            .source
            .clone_value()
            .view_facet_rows(move |rows| ShellListView::new(rows)?.get(position))?
            .with_provenance(input.provenance().clone());
        input.project_facet_output(row)
    }
}

impl CliOutputValue for ShellRowSelection {
    fn success(&self) -> Option<CliOutput> {
        let value: Result<_, CommandError> = Ok(self.rows.clone());
        Some(CliOutput::facet(value))
    }

    fn peek_facet(&self) -> Option<Peek<'_, 'static>> {
        Some(Peek::new(self.rows.as_ref()))
    }

    fn write_to(
        &self,
        format: OutputFormat,
        writer: &mut dyn Write,
        scope: &CancellationScope,
    ) -> Result<()> {
        write_facet(self.rows.as_ref(), format, writer, scope)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use cloud_terrastodon_execution::ValueProvenance;
    use facet::Facet;
    use teamy_cancellation::CancellationToken;

    #[derive(Facet)]
    struct Item {
        name: &'static str,
    }

    #[test]
    fn typed_views_are_bounded_by_the_visible_selection_and_inherit_its_restrictions() -> Result<()>
    {
        CancellationToken::new().with_scope(|scope| {
            let input = CliOutput::facet([Item { name: "excluded" }, Item { name: "shown" }]);
            let selected = ShellRowSelection::range(input, |_| 1..2, &scope)?;
            let rendered = selected
                .render(Some(OutputFormat::Json), false, &scope)?
                .unwrap();
            assert!(!rendered.contains("excluded"));
            assert!(rendered.contains("shown"));
            assert!(selected.success_view()?.is_some());
            assert!(ShellRowSelection::view(selected.clone_value(), 1).is_err());
            let restricted = selected
                .with_provenance(ValueProvenance::new().mark_hidden())
                .with_max_share_tokens(8);
            let row = ShellRowSelection::view(restricted, 0)?;
            assert_eq!(row.peek_facet().unwrap().get::<Item>()?.name, "shown");
            assert!(row.provenance().has_hidden_content());
            assert_eq!(row.max_share_tokens(), Some(8));
            Ok(())
        })
    }
}
