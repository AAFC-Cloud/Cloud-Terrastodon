use crate::SelectCommand;
use crate::shell_list_view::ShellListView;
use crate::shell_projection::ShellProjection;
use crate::shell_row_selection::ShellRowSelection;
use cloud_terrastodon_app::CliOutput;
use eyre::Result;
use eyre::ensure;
use eyre::eyre;
use facet_reflect::Peek;
use teamy_cancellation::CancellationScope;

/// One interactive selection request handed from a running `pick` stage to a UI host.
pub struct PickRequest {
    /// Optional prompt heading shown above the candidate items.
    pub prompt: Option<String>,
    /// The piped collection of candidate items to choose from.
    pub input: CliOutput,
}

impl PickRequest {
    /// Validate that the piped input is a non-empty list and return its item count.
    pub fn item_count(&self) -> Result<usize> {
        let value = self
            .input
            .peek_facet()
            .ok_or_else(|| eyre!("pick requires structured list input from a previous command"))?;
        let rows = ShellListView::new(value)
            .ok_or_else(|| eyre!("pick requires a list from a previous command"))?;
        let len = rows.len();
        ensure!(len > 0, "pick requires at least one item to choose from");
        Ok(len)
    }

    /// Project the item at `index` as a typed [`CliOutput`], preserving its reflected
    /// Facet type and value provenance.
    pub fn select_index(&self, index: usize) -> Result<CliOutput> {
        let len = self.item_count()?;
        ensure!(
            index < len,
            "selected index {index} is out of range for {len} items"
        );
        if self.input.renderer::<ShellRowSelection>().is_some() {
            return ShellRowSelection::view(self.input.clone_value(), index);
        }
        if let Some(projection) = self.input.renderer::<ShellProjection>() {
            return self
                .input
                .clone_value()
                .project_facet_output(projection.row(index)?);
        }
        self.input
            .clone_value()
            .view_facet(move |value| ShellListView::new(value)?.get(index))
    }

    /// Build single-line labels for terminal fuzzy picking.
    pub fn terminal_labels(&self, scope: &CancellationScope) -> Result<Vec<String>> {
        let value = self
            .input
            .peek_facet()
            .ok_or_else(|| eyre!("pick requires structured list input from a previous command"))?;
        let rows = ShellListView::new(value)
            .ok_or_else(|| eyre!("pick requires a list from a previous command"))?;
        let mut labels = Vec::with_capacity(rows.len());
        for (index, item) in rows.iter().enumerate() {
            scope.bail_if_cancelled()?;
            let item = item?;
            labels.push(Self::format_item_label(item, index));
        }
        Ok(labels)
    }

    fn format_item_label(value: Peek<'_, 'static>, index: usize) -> String {
        let inner = value.innermost_peek();
        if let Some(text) = inner.as_str() {
            return Self::single_line(text);
        }
        if let Ok(dynamic) = inner.into_dynamic_value()
            && let Some(text) = dynamic.as_str()
        {
            return Self::single_line(text);
        }
        for key in ["name", "display_name", "displayName", "title", "id"] {
            if let Some(field) = SelectCommand::named_field(inner, key) {
                let field_inner = field.innermost_peek();
                if let Some(text) = field_inner.as_str()
                    && !text.trim().is_empty()
                {
                    return Self::single_line(text);
                }
                if let Ok(json) = facet_json::peek_to_string(field_inner) {
                    let trimmed = json.trim_matches('"');
                    if !trimmed.is_empty() && trimmed != "null" {
                        return Self::single_line(trimmed);
                    }
                }
            }
        }
        facet_json::peek_to_string(inner)
            .map(|text| Self::single_line(&text))
            .unwrap_or_else(|_| format!("Item {}", index + 1))
    }

    fn single_line(text: &str) -> String {
        text.split_whitespace().collect::<Vec<_>>().join(" ")
    }
}
