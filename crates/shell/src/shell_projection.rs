use crate::SelectCommand;
use crate::ShellPipelineShape;
use crate::shell_list_view::ShellListView;
use crate::shell_row_selection::ShellRowSelection;
use cloud_terrastodon_app::CliOutput;
use cloud_terrastodon_app::CliOutputValue;
use cloud_terrastodon_app::OutputFormat;
use cloud_terrastodon_app::output::write_facet_peek;
use eyre::Result;
use eyre::ensure;
use eyre::eyre;
use facet_reflect::Peek;
use facet_value::Value;
use std::collections::BTreeMap;
use std::io::Write;
use std::sync::Arc;
use teamy_cancellation::CancellationScope;

/// A field projection renders only its visible data. Keep the immutable source
/// private so typed access cannot reveal discarded fields or filtered rows.
pub(crate) struct ShellProjection {
    source: CliOutput,
    // Restored records own only the typed fields that survived projection.
    detached: Option<Arc<Vec<BTreeMap<String, CliOutput>>>>,
    visible: CliOutput,
    pub shape: ShellPipelineShape,
    // A single selected column has list items instead of named record fields.
    column: Option<String>,
    // None means the source order is unchanged.
    positions: Option<Arc<Vec<usize>>>,
}

impl ShellProjection {
    pub fn detached(
        visible: CliOutput,
        shape: ShellPipelineShape,
        rows: Vec<BTreeMap<String, CliOutput>>,
    ) -> CliOutput {
        CliOutput::new(Self {
            source: visible.clone_value(),
            visible,
            shape,
            detached: Some(Arc::new(rows)),
            column: None,
            positions: None,
        })
    }

    pub fn project(
        input: CliOutput,
        value: Value,
        shape: ShellPipelineShape,
        fields: &[String],
    ) -> Result<CliOutput> {
        let visible = CliOutput::facet(value);
        let (source, positions) = match input.renderer::<Self>() {
            Some(previous) if fields.iter().all(|name| previous.contains(name)) => {
                (previous.source.clone_value(), previous.positions.clone())
            }
            // A traversal through a selected parent must never resolve a hidden
            // literal dotted key on the original record.
            Some(_) => return input.project_facet_output(visible),
            None => (input.clone_value(), None),
        };
        let column = (fields.len() == 1).then(|| fields[0].clone());
        let detached = input.renderer::<Self>().and_then(|p| p.detached.clone());
        input.project_facet_output(CliOutput::new(Self {
            source,
            detached,
            visible,
            shape,
            column,
            positions,
        }))
    }

    fn contains(&self, name: &str) -> bool {
        matches!(&self.shape, ShellPipelineShape::Projection { fields, .. }
            if fields.iter().any(|(key, _)| key == name))
    }

    fn position(&self, index: usize) -> Option<usize> {
        match &self.positions {
            Some(positions) => positions.get(index).copied(),
            None => Some(index),
        }
    }

    pub fn reorder(
        &self,
        mut positions: Vec<usize>,
        rows: Vec<Value>,
        scope: &CancellationScope,
    ) -> Result<CliOutput> {
        let list = self
            .peek_facet()
            .and_then(ShellListView::new)
            .ok_or_else(|| eyre!("expected projected rows"))?;
        for index in &mut positions {
            scope.bail_if_cancelled()?;
            ensure!(*index < list.len(), "invalid projected row");
            *index = self
                .position(*index)
                .ok_or_else(|| eyre!("missing source row"))?;
        }
        Ok(CliOutput::new(Self {
            source: self.source.clone_value(),
            detached: self.detached.clone(),
            visible: CliOutput::facet(rows),
            shape: self.shape.clone(),
            column: self.column.clone(),
            positions: Some(Arc::new(positions)),
        }))
    }

    fn source_row(&self, index: usize) -> Result<CliOutput> {
        let position = self
            .position(index)
            .ok_or_else(|| eyre!("invalid projected row"))?;
        if self.source.renderer::<ShellRowSelection>().is_some() {
            ShellRowSelection::view(self.source.clone_value(), position)
        } else {
            self.source
                .clone_value()
                .view_facet(move |rows| ShellListView::new(rows)?.get(position))
        }
    }

    pub fn row(&self, index: usize) -> Result<CliOutput> {
        let mut detached = None;
        if let Some(rows) = &self.detached {
            let row = self
                .position(index)
                .and_then(|i| rows.get(i))
                .ok_or_else(|| eyre!("invalid detached row"))?;
            if let Some(column) = &self.column {
                return row
                    .get(column)
                    .map(CliOutput::clone_value)
                    .ok_or_else(|| eyre!("missing column"));
            }
            detached = Some(Arc::new(vec![
                row.iter()
                    .map(|(k, v)| (k.clone(), v.clone_value()))
                    .collect(),
            ]));
        }
        let source = self.source_row(index)?;
        if let Some(column) = self.column.clone() {
            return source
                .view_facet(move |row| SelectCommand::field(row.innermost_peek(), &column).ok());
        }
        Ok(CliOutput::new(Self {
            source,
            detached,
            visible: self
                .visible
                .clone_value()
                .view_facet(move |rows| ShellListView::new(rows)?.get(index))?,
            shape: self
                .shape
                .clone()
                .picked_item()?
                .ok_or_else(|| eyre!("missing projected row type"))?,
            column: None,
            positions: None,
        }))
    }

    pub fn field(&self, index: Option<usize>, name: &str) -> Option<Peek<'_, 'static>> {
        if !self.contains(name)
            || index.is_some()
                != matches!(
                    self.shape,
                    ShellPipelineShape::Projection { list: true, .. }
                )
        {
            return None;
        }
        if let Some(rows) = &self.detached {
            return rows
                .get(self.position(index.unwrap_or(0))?)?
                .get(name)?
                .peek_facet();
        }
        let source = match index {
            Some(index) => {
                let position = self.position(index)?;
                if let Some(selection) = self.source.renderer::<ShellRowSelection>() {
                    selection.peek(position)?
                } else {
                    ShellListView::new(self.source.peek_facet()?)?.get(position)?
                }
            }
            None => self.source.peek_facet()?,
        };
        SelectCommand::field(source.innermost_peek(), name).ok()
    }

    pub fn view_field(&self, index: Option<usize>, name: &str) -> Result<Option<CliOutput>> {
        if self.field(index, name).is_none() {
            return Ok(None);
        }
        if let Some(rows) = &self.detached {
            return Ok(self
                .position(index.unwrap_or(0))
                .and_then(|i| rows.get(i))
                .and_then(|row| row.get(name))
                .map(CliOutput::clone_value));
        }
        let source = match index {
            Some(index) => self.source_row(index)?,
            None => self.source.clone_value(),
        };
        let name = name.to_owned();
        source
            .view_facet(move |row| SelectCommand::field(row.innermost_peek(), &name).ok())
            .map(Some)
    }
}

impl CliOutputValue for ShellProjection {
    fn success(&self) -> Option<CliOutput> {
        self.visible.success_view().ok().flatten()
    }

    fn peek_facet(&self) -> Option<Peek<'_, 'static>> {
        self.visible.peek_facet()
    }

    fn write_to(
        &self,
        format: OutputFormat,
        writer: &mut dyn Write,
        _scope: &CancellationScope,
    ) -> Result<()> {
        write_facet_peek(
            self.peek_facet()
                .ok_or_else(|| eyre!("missing projected value"))?,
            format,
            writer,
        )
    }
}
