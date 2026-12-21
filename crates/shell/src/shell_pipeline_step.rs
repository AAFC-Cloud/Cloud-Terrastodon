use crate::shell_list_view::ShellListView;
use cloud_terrastodon_app::CliOutput;
use facet_reflect::Peek;

/// A completed command and the earlier step that supplied its input, if any.
/// Command names deliberately omit arguments. Only materialized, visible
/// values are retained. A lazy stream is never drained by the inspector.
#[derive(Debug)]
pub struct ShellPipelineStep {
    pub command: String,
    pub input_from: Option<usize>,
    pub output: Option<CliOutput>,
    /// For a traced row transformation, the zero-based input index that produced
    /// each output row, in delivery order. Equal values can have distinct origins.
    pub input_rows: Option<Vec<usize>>,
}

impl ShellPipelineStep {
    fn rows(&self) -> Option<ShellListView<'_>> {
        ShellListView::new(self.output.as_ref()?.peek_facet_rows()?)
    }

    /// Number of materialized rows in the pipeline view, when it is a list.
    pub fn row_count(&self) -> Option<usize> {
        self.rows().map(ShellListView::len)
    }

    /// Borrow an individual row without converting the collection to text or JSON.
    pub fn row(&self, index: usize) -> Option<Peek<'_, 'static>> {
        self.rows()?.get(index)
    }
}
