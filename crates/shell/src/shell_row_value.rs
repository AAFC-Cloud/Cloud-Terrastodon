use crate::shell_list_view::ShellListView;
use crate::shell_row_selection::ShellRowSelection;
use crate::shell_stream::StreamSubscription;
use cloud_terrastodon_app::CliOutput;
use eyre::Result;
use facet_reflect::Peek;
use facet_value::Value;
use std::sync::OnceLock;

/// A row's expression value and its original Facet data, when it still has a typed source.
#[derive(Clone, Copy)]
pub(crate) enum ShellRowValue<'a> {
    Dynamic(&'a Value),
    /// A live handle for a pipeline source, with a lazy snapshot for field indexing.
    Stream {
        source: &'a StreamSubscription,
        snapshot: &'a OnceLock<Value>,
    },
    Reflected {
        value: &'a Value,
        source: &'a CliOutput,
        index: Option<usize>,
    },
}

impl<'a> ShellRowValue<'a> {
    pub(crate) fn value(self) -> &'a Value {
        match self {
            Self::Dynamic(value) | Self::Reflected { value, .. } => value,
            Self::Stream { source, snapshot } => snapshot.get_or_init(|| {
                let rows = source
                    .snapshot()
                    .into_iter()
                    .map(|row| row.as_ref().clone())
                    .collect::<Vec<_>>();
                facet_value::VArray::from(rows).into()
            }),
        }
    }

    pub(crate) fn peek(self) -> Option<Peek<'a, 'static>> {
        let Self::Reflected { source, index, .. } = self else {
            return None;
        };
        if let Some(index) = index
            && let Some(rows) = source.renderer::<ShellRowSelection>()
        {
            return rows.peek(index);
        }
        Self::project(source.peek_facet_rows()?, index)
    }

    pub(crate) fn view(
        self,
        project: impl for<'v> Fn(Peek<'v, 'static>) -> Option<Peek<'v, 'static>> + Send + Sync + 'static,
    ) -> Result<Option<CliOutput>> {
        let Self::Reflected { source, index, .. } = self else {
            return Ok(None);
        };
        if let Some(index) = index
            && source.renderer::<ShellRowSelection>().is_some()
        {
            return ShellRowSelection::view(source.clone_value(), index)?
                .view_facet(project)
                .map(Some);
        }
        source
            .clone_value()
            .view_facet_rows(move |value| project(Self::project(value, index)?))
            .map(Some)
    }

    fn project<'v>(value: Peek<'v, 'static>, index: Option<usize>) -> Option<Peek<'v, 'static>> {
        match index {
            Some(index) => ShellListView::new(value)?.get(index),
            None => Some(value),
        }
    }
}
