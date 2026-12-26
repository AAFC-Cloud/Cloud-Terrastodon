use eyre::Result;
use eyre::eyre;

/// The extent and visibility rule for a static export. A selection is a
/// layer filter, while a viewport is a crop of the complete drawing.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub(super) enum CanvasExportRegion {
    #[default]
    All,
    View,
    Selection,
}

impl CanvasExportRegion {
    pub const ALL: [Self; 3] = [Self::All, Self::View, Self::Selection];

    pub fn parse(segment: &str) -> Result<Self> {
        match segment {
            "all" => Ok(Self::All),
            "view" => Ok(Self::View),
            "selection" => Ok(Self::Selection),
            _ => Err(eyre!("Choose all, view or selection for image export")),
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::All => "All",
            Self::View => "View",
            Self::Selection => "Selection",
        }
    }

    pub fn description(self) -> &'static str {
        match self {
            Self::All => "Full drawing",
            Self::View => "Saved viewport",
            Self::Selection => "Selection and attached labels",
        }
    }
}
