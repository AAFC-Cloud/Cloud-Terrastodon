use crate::reflected_value::ReflectedValue;
use crate::reflected_value_kind::ReflectedValueKind;
use crate::reflected_value_presentation_descriptor::ReflectedValuePresentationDescriptor;
use facet::Facet;
use jiff::Timestamp;
use jiff::tz::TimeZone;

/// User-selectable cell presentation format for a [`crate::reflected_table::ReflectedTable`] column.
///
/// Designed to stay Facet-serializable so column presentation preferences persist cleanly
/// between sessions while allowing registry-backed custom presentations via [`Self::Custom`].
#[derive(Clone, Debug, Default, PartialEq, Eq, Facet)]
#[repr(C)]
pub enum ReflectedValuePresentation {
    /// Follow the column's declared default presentation (or the type's standard format).
    #[default]
    Auto,
    /// Standard compact display or linked value from table semantics.
    Default,
    /// Human-readable elapsed or remaining time delta relative to now (e.g. `14s ago`, `in 5m`).
    RelativeTime,
    /// Timestamp formatted in the local system timezone (`YYYY-MM-DD HH:MM:SS`).
    LocalDateTime,
    /// Timestamp formatted in UTC ISO-8601 / RFC 3339 (`YYYY-MM-DDTHH:MM:SSZ`).
    UtcDateTime,
    /// Abbreviated numeric format (`42.5K`, `1.4M`) or concise compound summary.
    Compact,
    /// Expanded unformatted representation (such as full resource ID or exact scalar value).
    Full,
    /// Compact JSON representation respecting `#[facet(sensitive)]`.
    Json,
    /// Custom presentation registered for a Facet type under a stable identifier.
    Custom(String),
}

impl ReflectedValuePresentation {
    const TIMESTAMP_OPTIONS: [Self; 5] = [
        Self::Auto,
        Self::LocalDateTime,
        Self::RelativeTime,
        Self::UtcDateTime,
        Self::Json,
    ];
    const NUMERIC_OPTIONS: [Self; 4] = [Self::Auto, Self::Default, Self::Compact, Self::Json];
    const TEXT_OPTIONS: [Self; 4] = [Self::Auto, Self::Default, Self::Full, Self::Json];
    const COMPOUND_OPTIONS: [Self; 3] = [Self::Auto, Self::Compact, Self::Json];

    /// Short human-readable label for column-management dropdowns.
    #[must_use]
    pub fn label(&self) -> &str {
        match self {
            Self::Auto => "Auto",
            Self::Default => "Default",
            Self::RelativeTime => "Time delta",
            Self::LocalDateTime => "Local timestamp",
            Self::UtcDateTime => "UTC (ISO-8601)",
            Self::Compact => "Compact",
            Self::Full => "Full",
            Self::Json => "JSON",
            Self::Custom(id) => id.as_str(),
        }
    }

    /// Short human-readable label resolving any registered [`Self::Custom`] descriptor.
    #[must_use]
    pub fn label_with_custom<'a>(
        &'a self,
        custom: &[ReflectedValuePresentationDescriptor],
    ) -> &'a str {
        if let Self::Custom(id) = self
            && let Some(descriptor) = custom.iter().find(|entry| entry.id == id)
        {
            return descriptor.label;
        }
        self.label()
    }

    /// Built-in presentations relevant to a column of the detected `kind` and `column_default`.
    #[must_use]
    pub fn options_for(kind: ReflectedValueKind, column_default: &Self) -> &'static [Self] {
        if matches!(
            column_default,
            Self::RelativeTime | Self::LocalDateTime | Self::UtcDateTime
        ) {
            return &Self::TIMESTAMP_OPTIONS;
        }
        match kind {
            ReflectedValueKind::Timestamp => &Self::TIMESTAMP_OPTIONS,
            ReflectedValueKind::Numeric => &Self::NUMERIC_OPTIONS,
            ReflectedValueKind::Compound => &Self::COMPOUND_OPTIONS,
            ReflectedValueKind::Text | ReflectedValueKind::Other => &Self::TEXT_OPTIONS,
        }
    }

    /// Built-in plus registered custom presentations relevant to a column.
    #[must_use]
    pub fn options_with_custom(
        kind: ReflectedValueKind,
        column_default: &Self,
        custom: &[ReflectedValuePresentationDescriptor],
    ) -> Vec<Self> {
        let mut options = Self::options_for(kind, column_default).to_vec();
        for descriptor in custom {
            let candidate = Self::Custom(descriptor.id.to_owned());
            if !options.contains(&candidate) {
                options.push(candidate);
            }
        }
        if matches!(column_default, Self::Custom(_)) && !options.contains(column_default) {
            options.push(column_default.clone());
        }
        options
    }

    /// Resolve `Auto` against a column's declared default presentation.
    #[must_use]
    pub fn resolve<'a>(&'a self, column_default: &'a Self) -> &'a Self {
        match self {
            Self::Auto => match column_default {
                Self::Auto => &Self::Default,
                other => other,
            },
            other => other,
        }
    }

    /// Label shown in a dropdown when `self` is selected, noting what `Auto` resolves to.
    #[must_use]
    pub fn selected_label(&self, column_default: &Self) -> String {
        self.selected_label_with_custom(column_default, &[])
    }

    /// Label shown in a dropdown when `self` is selected, resolving custom presentation labels.
    #[must_use]
    pub fn selected_label_with_custom(
        &self,
        column_default: &Self,
        custom: &[ReflectedValuePresentationDescriptor],
    ) -> String {
        if *self == Self::Auto {
            let resolved = self.resolve(column_default);
            if *resolved == Self::Default {
                "Auto".to_owned()
            } else {
                format!("Auto ({})", resolved.label_with_custom(custom))
            }
        } else {
            self.label_with_custom(custom).to_owned()
        }
    }

    /// Format `value` under this presentation, or return `None` when the caller should
    /// fall back to its standard `ReflectedTableSemantics::table_text` rendering.
    #[must_use]
    pub fn format_value(
        &self,
        value: ReflectedValue<'_>,
        column_default: &Self,
        now: Timestamp,
    ) -> Option<String> {
        let effective = self.resolve(column_default);
        match effective {
            Self::Auto | Self::Default | Self::Custom(_) => None,
            Self::RelativeTime => value
                .as_timestamp()
                .map(|timestamp| Self::format_timestamp_delta(timestamp, now)),
            Self::LocalDateTime => value.as_timestamp().map(Self::format_timestamp_local),
            Self::UtcDateTime => value.as_timestamp().map(Self::format_timestamp_utc),
            Self::Compact => {
                if let Some(timestamp) = value.as_timestamp() {
                    return Some(Self::format_timestamp_delta(timestamp, now));
                }
                if let Some(number) = value.as_i128() {
                    return Some(Self::format_compact_i128(number));
                }
                if let Some(number) = value.as_f64() {
                    return Some(Self::format_compact_f64(number));
                }
                value.table_compound_summary()
            }
            Self::Full => {
                if let Some(timestamp) = value.as_timestamp() {
                    return Some(timestamp.to_string());
                }
                value.table_text()
            }
            Self::Json => Some(value.redacted_json_compact()),
        }
    }

    /// Format a timestamp as a concise relative delta (`12s ago`, `in 5m`, `just now`).
    #[must_use]
    pub fn format_timestamp_delta(timestamp: Timestamp, now: Timestamp) -> String {
        let delta_secs = timestamp.as_second().saturating_sub(now.as_second());
        let abs = delta_secs.unsigned_abs();
        if abs == 0 {
            return "just now".to_owned();
        }
        let magnitude = if abs < 60 {
            format!("{abs}s")
        } else if abs < 3_600 {
            let minutes = abs / 60;
            let seconds = abs % 60;
            if seconds == 0 {
                format!("{minutes}m")
            } else {
                format!("{minutes}m {seconds}s")
            }
        } else if abs < 86_400 {
            let hours = abs / 3_600;
            let minutes = (abs % 3_600) / 60;
            if minutes == 0 {
                format!("{hours}h")
            } else {
                format!("{hours}h {minutes}m")
            }
        } else {
            let days = abs / 86_400;
            let hours = (abs % 86_400) / 3_600;
            if days < 30 && hours > 0 {
                format!("{days}d {hours}h")
            } else {
                format!("{days}d")
            }
        };
        if delta_secs < 0 {
            format!("{magnitude} ago")
        } else {
            format!("in {magnitude}")
        }
    }

    /// Format a timestamp in the user's local system timezone (`YYYY-MM-DD HH:MM:SS`).
    #[must_use]
    pub fn format_timestamp_local(timestamp: Timestamp) -> String {
        timestamp
            .to_zoned_datetime(TimeZone::system())
            .strftime("%Y-%m-%d %H:%M:%S")
            .to_string()
    }

    /// Format a timestamp in UTC RFC 3339 seconds precision (`YYYY-MM-DDTHH:MM:SSZ`).
    #[must_use]
    pub fn format_timestamp_utc(timestamp: Timestamp) -> String {
        timestamp.strftime("%Y-%m-%dT%H:%M:%SZ").to_string()
    }

    #[must_use]
    pub fn format_compact_i128(value: i128) -> String {
        let sign = if value < 0 { "-" } else { "" };
        let abs = value.unsigned_abs();
        #[expect(
            clippy::cast_precision_loss,
            reason = "compact display units (K/M/B) intentionally round to 2 decimal places"
        )]
        if abs >= 1_000_000_000 {
            format!("{sign}{:.2}B", abs as f64 / 1_000_000_000.0)
        } else if abs >= 1_000_000 {
            format!("{sign}{:.2}M", abs as f64 / 1_000_000.0)
        } else if abs >= 10_000 {
            format!("{sign}{:.1}K", abs as f64 / 1_000.0)
        } else {
            value.to_string()
        }
    }

    #[must_use]
    pub fn format_compact_f64(value: f64) -> String {
        if !value.is_finite() {
            return value.to_string();
        }
        let abs = value.abs();
        if abs >= 1_000_000_000.0 {
            format!("{:.2}B", value / 1_000_000_000.0)
        } else if abs >= 1_000_000.0 {
            format!("{:.2}M", value / 1_000_000.0)
        } else if abs >= 10_000.0 {
            format!("{:.1}K", value / 1_000.0)
        } else {
            format!("{value:.2}")
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formats_past_present_and_future_timestamp_deltas() -> eyre::Result<()> {
        let now: Timestamp = "2026-12-24T06:00:00Z".parse()?;
        let past: Timestamp = "2026-12-24T05:57:30Z".parse()?;
        let future: Timestamp = "2026-12-24T08:15:00Z".parse()?;
        assert_eq!(
            ReflectedValuePresentation::format_timestamp_delta(now, now),
            "just now"
        );
        assert_eq!(
            ReflectedValuePresentation::format_timestamp_delta(past, now),
            "2m 30s ago"
        );
        assert_eq!(
            ReflectedValuePresentation::format_timestamp_delta(future, now),
            "in 2h 15m"
        );
        assert_eq!(
            ReflectedValuePresentation::format_timestamp_utc(now),
            "2026-12-24T06:00:00Z"
        );
        Ok(())
    }

    #[test]
    fn formats_compact_integers_and_preserves_legacy_and_custom_json_roundtrips() -> eyre::Result<()>
    {
        assert_eq!(ReflectedValuePresentation::format_compact_i128(420), "420");
        assert_eq!(
            ReflectedValuePresentation::format_compact_i128(42_500),
            "42.5K"
        );
        assert_eq!(
            ReflectedValuePresentation::format_compact_i128(3_140_000),
            "3.14M"
        );
        // Existing persisted unit variants keep exact string wire representation.
        let json = facet_json::to_string(&ReflectedValuePresentation::LocalDateTime)?;
        assert_eq!(json, "\"LocalDateTime\"");
        let decoded: ReflectedValuePresentation = facet_json::from_str(&json)?;
        assert_eq!(decoded, ReflectedValuePresentation::LocalDateTime);

        // Custom presentations round-trip cleanly alongside built-in variants.
        let custom = ReflectedValuePresentation::Custom("azure.resource_group.arm_id".to_owned());
        let custom_json = facet_json::to_string(&custom)?;
        let decoded_custom: ReflectedValuePresentation = facet_json::from_str(&custom_json)?;
        assert_eq!(decoded_custom, custom);

        let descriptors = [ReflectedValuePresentationDescriptor {
            id: "azure.resource_group.arm_id",
            label: "ARM resource ID",
        }];
        assert_eq!(custom.label_with_custom(&descriptors), "ARM resource ID");
        assert_eq!(
            ReflectedValuePresentation::Auto.selected_label_with_custom(&custom, &descriptors),
            "Auto (ARM resource ID)"
        );
        Ok(())
    }
}
