use eframe::egui::Color32;

/// Visual formatting tags in an Azure Pipelines log line.
///
/// [Azure Pipelines formatting commands](https://learn.microsoft.com/en-us/azure/devops/pipelines/scripts/logging-commands?view=azure-devops#formatting-commands).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum AzureDevOpsPipelineLogMarker {
    Group,
    EndGroup,
    Section,
    Warning,
    Error,
    Debug,
    Command,
}

impl AzureDevOpsPipelineLogMarker {
    pub fn split(line: &str) -> (Option<Self>, &str) {
        let Some((command, message)) = line
            .strip_prefix("##[")
            .and_then(|line| line.split_once(']'))
        else {
            return (None, line);
        };
        let marker = match command {
            "group" => Self::Group,
            "endgroup" => Self::EndGroup,
            "section" => Self::Section,
            "warning" => Self::Warning,
            "error" => Self::Error,
            "debug" => Self::Debug,
            "command" => Self::Command,
            _ => return (None, line),
        };
        (Some(marker), message)
    }

    pub fn color(self) -> Color32 {
        match self {
            Self::Group | Self::EndGroup => Color32::from_rgb(194, 203, 221),
            Self::Section => Color32::from_rgb(108, 216, 145),
            Self::Warning => Color32::from_rgb(248, 199, 96),
            Self::Error => Color32::from_rgb(255, 127, 134),
            Self::Debug => Color32::from_rgb(188, 154, 233),
            Self::Command => Color32::from_rgb(117, 187, 255),
        }
    }
}
