use super::azure_devops_pipeline_log_marker::AzureDevOpsPipelineLogMarker;
use crate::terminal_text_style::TerminalTextStyle;
use jiff::Timestamp;
use std::ops::Range;

/// The source and formatted spans of a numbered pipeline log row.
#[derive(Debug)]
pub(super) struct AzureDevOpsPipelineLogLine {
    pub raw: Range<usize>,
    pub message: Range<usize>,
    pub marker: Option<AzureDevOpsPipelineLogMarker>,
    pub initial_style: TerminalTextStyle,
    /// After the closing marker, or after the last line of a still-open group.
    pub group_end: Option<usize>,
}

impl AzureDevOpsPipelineLogLine {
    pub fn new(source: &str, offset: usize, style: TerminalTextStyle) -> Self {
        let raw = source
            .strip_suffix('\n')
            .map_or(source, |line| line.strip_suffix('\r').unwrap_or(line));
        let body = raw.strip_prefix('\u{feff}').unwrap_or(raw);
        let body = body.split_once(' ').map_or(body, |(prefix, message)| {
            // Azure timestamps the stored lines. Preserve other prefixes, including
            // times in the program output that lack the service's full timestamp.
            if prefix.len() >= 20 && prefix.ends_with('Z') && prefix.parse::<Timestamp>().is_ok() {
                message
            } else {
                body
            }
        });
        let (marker, message) = AzureDevOpsPipelineLogMarker::split(body);
        let end = offset + raw.len();
        Self {
            raw: offset..end,
            message: end - message.len()..end,
            marker,
            initial_style: style,
            group_end: None,
        }
    }
}
