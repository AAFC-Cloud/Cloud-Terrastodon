use cloud_terrastodon_azure_cli::cost::AzureCostGranularityCli;

/// UI granularity mode for Cost Analysis aggregation.
///
/// The underlying Cost Management query fetches daily rows so switching between
/// `Accumulated`, `Daily`, and `None` (total) is purely local and never re-queries Azure.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Hash)]
pub(crate) enum CostGranularityOption {
    #[default]
    Accumulated,
    Daily,
    None,
}

impl CostGranularityOption {
    pub const ALL: [Self; 3] = [Self::Accumulated, Self::Daily, Self::None];

    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Accumulated => "Accumulated",
            Self::Daily => "Daily",
            Self::None => "None",
        }
    }

    #[must_use]
    pub const fn to_cli_granularity(self) -> AzureCostGranularityCli {
        match self {
            Self::Accumulated | Self::Daily => AzureCostGranularityCli::Daily,
            Self::None => AzureCostGranularityCli::None,
        }
    }
}
