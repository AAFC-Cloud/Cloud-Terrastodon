use crate::entra_application_credential_metadata::EntraApplicationCredentialMetadata;
use crate::entra_application_credential_status::EntraApplicationCredentialStatus;
use cloud_terrastodon_azure::ArbitraryJson;
use facet::Facet;
use jiff::Span;
use jiff::Timestamp;
use jiff::fmt::friendly::Designator;
use jiff::fmt::friendly::Spacing;
use jiff::fmt::friendly::SpanPrinter;

/// Visible credential metadata with no credential material or hints.
#[derive(Facet)]
pub(crate) struct EntraApplicationCredentialRow {
    pub index: usize,
    pub name: Option<String>,
    pub status: &'static str,
    pub starts: Option<String>,
    pub expires: Option<String>,
}

impl EntraApplicationCredentialRow {
    pub fn new(index: usize, credential: &ArbitraryJson, now: Timestamp, demo_mode: bool) -> Self {
        let metadata = EntraApplicationCredentialMetadata::read(credential);
        Self {
            index,
            name: metadata
                .as_ref()
                .and_then(|entry| entry.display_name.as_ref())
                .filter(|name| !demo_mode && !name.is_empty())
                .cloned(),
            status: metadata
                .as_ref()
                .map_or(EntraApplicationCredentialStatus::Unknown, |entry| {
                    entry.status(now)
                })
                .label(),
            starts: metadata
                .as_ref()
                .and_then(|entry| entry.start_date_time)
                .map(|value| credential_timestamp(value, now)),
            expires: metadata
                .as_ref()
                .and_then(|entry| entry.end_date_time)
                .map(|value| credential_timestamp(value, now)),
        }
    }
}

fn credential_timestamp(value: Timestamp, now: Timestamp) -> String {
    let absolute = value.strftime("%Y-%m-%d %H:%M UTC");
    let seconds = value.duration_since(now).as_secs();
    let relative = match seconds.unsigned_abs() {
        86_400.. => Span::new().days(seconds / 86_400),
        3_600.. => Span::new().hours(seconds / 3_600),
        60.. => Span::new().minutes(seconds / 60),
        1.. => Span::new().seconds(seconds),
        0 => return format!("{absolute} (just now)"),
    };
    let relative = SpanPrinter::new()
        .designator(Designator::Verbose)
        .spacing(Spacing::BetweenUnitsAndDesignators)
        .span_to_string(&relative);
    let future = if seconds > 0 { " from now" } else { "" };
    format!("{absolute} ({relative}{future})")
}

#[cfg(test)]
mod tests {
    use super::*;
    use jiff::SignedDuration;

    #[test]
    fn credential_dates_include_the_direction_from_now() {
        let now = Timestamp::UNIX_EPOCH;
        let delta = SignedDuration::from_hours(21 * 24);
        assert!(credential_timestamp(now - delta, now).ends_with("(21 days ago)"));
        assert!(credential_timestamp(now + delta, now).ends_with("(21 days from now)"));
    }
}
