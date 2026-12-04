use super::azure_devops_pipeline_log_line::AzureDevOpsPipelineLogLine;
use super::azure_devops_pipeline_log_marker::AzureDevOpsPipelineLogMarker;
use cloud_terrastodon_azure_devops::AzureDevOpsBuildLog;
use std::collections::BTreeSet;
use std::sync::Weak;

/// The view options and search results for a log in one egui tab.
#[derive(Clone, Default)]
pub(super) struct AzureDevOpsPipelineLogViewState {
    pub log: Weak<AzureDevOpsBuildLog>,
    pub show_raw: bool,
    pub query: String,
    pub matches: Vec<usize>,
    pub selected_match: Option<usize>,
    pub visible: Vec<usize>,
    pub collapsed: BTreeSet<usize>,
}

impl AzureDevOpsPipelineLogViewState {
    pub fn update_visible_rows(&mut self, lines: &[AzureDevOpsPipelineLogLine]) {
        self.visible.clear();
        let mut row = 0;
        while let Some(line) = lines.get(row) {
            if self.show_raw || line.marker != Some(AzureDevOpsPipelineLogMarker::EndGroup) {
                self.visible.push(row);
            }
            if !self.show_raw
                && self.collapsed.contains(&row)
                && let Some(end) = line.group_end
            {
                row = end;
            } else {
                row += 1;
            }
        }
    }

    pub fn toggle_group(&mut self, line: usize) {
        if !self.collapsed.remove(&line) {
            self.collapsed.insert(line);
        }
    }

    pub fn expose_match(
        &mut self,
        line: usize,
        lines: &[AzureDevOpsPipelineLogLine],
    ) -> Option<usize> {
        let previous_count = self.collapsed.len();
        self.collapsed
            .retain(|&group| group >= line || lines[group].group_end.is_none_or(|end| end <= line));
        if previous_count != self.collapsed.len() {
            self.update_visible_rows(lines);
        }
        self.visible.binary_search(&line).ok()
    }
}
