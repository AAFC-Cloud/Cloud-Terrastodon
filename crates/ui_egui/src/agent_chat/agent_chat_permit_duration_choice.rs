use facet::Facet;
use jiff::Span;
use jiff::ToSpan;

/// Valid discrete expiration durations for a scoped Agent Chat permit.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Facet)]
#[facet(rename_all = "kebab-case")]
#[repr(u8)]
pub(super) enum AgentChatPermitDurationChoice {
    /// Expire 15 minutes after granting.
    Minutes15,
    /// Expire 1 hour after granting.
    Hours1,
    /// Expire 8 hours after granting.
    #[default]
    Hours8,
    /// Expire 24 hours after granting.
    Hours24,
    /// Expire 7 days after granting.
    Days7,
    /// Expire 30 days after granting.
    Days30,
    /// Do not set a time-based expiration.
    Unlimited,
}

impl AgentChatPermitDurationChoice {
    pub(super) const MAX_STEP: usize = 6;

    pub(super) const fn step_index(self) -> usize {
        match self {
            Self::Minutes15 => 0,
            Self::Hours1 => 1,
            Self::Hours8 => 2,
            Self::Hours24 => 3,
            Self::Days7 => 4,
            Self::Days30 => 5,
            Self::Unlimited => 6,
        }
    }

    pub(super) const fn from_step_index(step: usize) -> Self {
        match step {
            0 => Self::Minutes15,
            1 => Self::Hours1,
            2 => Self::Hours8,
            3 => Self::Hours24,
            4 => Self::Days7,
            5 => Self::Days30,
            _ => Self::Unlimited,
        }
    }

    pub(super) const fn label(self) -> &'static str {
        match self {
            Self::Minutes15 => "15 minutes",
            Self::Hours1 => "1 hour",
            Self::Hours8 => "8 hours",
            Self::Hours24 => "24 hours",
            Self::Days7 => "7 days",
            Self::Days30 => "30 days",
            Self::Unlimited => "Unlimited",
        }
    }

    pub(super) fn grant_timespan(self) -> Option<Span> {
        match self {
            Self::Minutes15 => Some(15.minutes()),
            Self::Hours1 => Some(1.hour()),
            Self::Hours8 => Some(8.hours()),
            Self::Hours24 => Some(24.hours()),
            Self::Days7 => Some(7.days()),
            Self::Days30 => Some(30.days()),
            Self::Unlimited => None,
        }
    }
}
