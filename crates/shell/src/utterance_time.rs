use facet::Facet;
#[derive(Debug, Clone, PartialEq, Eq, Facet)]
#[cfg_attr(debug_assertions, facet(deny_unknown_fields))]
#[facet(rename_all = "kebab-case")]
#[repr(u8)]
pub enum UtteranceTime {
    Exact(Timestamp),
    Bounded {
        #[facet(default)]
        not_before: Option<Timestamp>,
        #[facet(default)]
        not_after: Option<Timestamp>,
    },
}
use jiff::Timestamp;
use std::fmt::Display;
use std::fmt::Formatter;
use std::fmt::{self};
impl Display for UtteranceTime {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        let clock = |t: Option<Timestamp>| {
            t.map_or_else(|| "?".to_owned(), |v| v.strftime("%H:%M").to_string())
        };
        match self {
            Self::Exact(t) => write!(f, "{t}"),
            Self::Bounded {
                not_before,
                not_after,
            } => write!(
                f,
                "~{}–{} (chime-bounded)",
                clock(*not_before),
                clock(*not_after)
            ),
        }
    }
}
cloud_terrastodon_registry::register_thing!(UtteranceTime);
