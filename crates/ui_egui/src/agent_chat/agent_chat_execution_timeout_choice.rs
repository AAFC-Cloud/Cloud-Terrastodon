use facet::Facet;
use std::time::Duration;

/// Optional per-execution timeout attached to an Agent Chat stage run or permit.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Facet)]
#[facet(rename_all = "kebab-case")]
#[repr(u8)]
pub(super) enum AgentChatExecutionTimeoutChoice {
    /// Use the operation's default execution timeout.
    #[default]
    Default,
    /// Cancel execution after 15 seconds.
    Seconds15,
    /// Cancel execution after 30 seconds.
    Seconds30,
    /// Cancel execution after 1 minute.
    Minutes1,
    /// Cancel execution after 5 minutes.
    Minutes5,
    /// Cancel execution after 15 minutes.
    Minutes15,
}

impl AgentChatExecutionTimeoutChoice {
    pub(super) const fn from_variant_index(index: usize) -> Option<Self> {
        match index {
            0 => Some(Self::Default),
            1 => Some(Self::Seconds15),
            2 => Some(Self::Seconds30),
            3 => Some(Self::Minutes1),
            4 => Some(Self::Minutes5),
            5 => Some(Self::Minutes15),
            _ => None,
        }
    }

    pub(super) const fn label(self) -> &'static str {
        match self {
            Self::Default => "Default",
            Self::Seconds15 => "15s",
            Self::Seconds30 => "30s",
            Self::Minutes1 => "1m",
            Self::Minutes5 => "5m",
            Self::Minutes15 => "15m",
        }
    }

    pub(super) const fn duration(self) -> Option<Duration> {
        match self {
            Self::Default => None,
            Self::Seconds15 => Some(Duration::from_secs(15)),
            Self::Seconds30 => Some(Duration::from_secs(30)),
            Self::Minutes1 => Some(Duration::from_secs(60)),
            Self::Minutes5 => Some(Duration::from_secs(300)),
            Self::Minutes15 => Some(Duration::from_secs(900)),
        }
    }
}
