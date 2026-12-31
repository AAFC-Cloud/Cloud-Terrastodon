use cloud_terrastodon_azure::AzureResourceGroupId;
use cloud_terrastodon_azure::AzureResourceGroupName;
use cloud_terrastodon_azure::Slug;
use cloud_terrastodon_azure::SubscriptionId;
use jiff::civil::Date;

/// Format a monetary amount using the currency symbol rules:
/// `CAD` -> `CA$`, `USD` -> `$`, other non-empty ISO codes -> `CODE `.
#[must_use]
pub(crate) fn format_currency(amount: f64, currency: &str) -> String {
    if !amount.is_finite() {
        return "—".to_owned();
    }
    let abs = amount.abs();
    let sign = if amount < 0.0 && abs >= 0.005 {
        "-"
    } else {
        ""
    };
    let number = format_thousands_two_decimals(abs);
    let trimmed = currency.trim();
    if trimmed.eq_ignore_ascii_case("CAD") {
        format!("{sign}CA${number}")
    } else if trimmed.eq_ignore_ascii_case("USD") {
        format!("{sign}${number}")
    } else if trimmed.is_empty() {
        format!("{sign}{number}")
    } else {
        format!("{sign}{} {number}", trimmed.to_ascii_uppercase())
    }
}

/// Format a compact currency axis label (for example `CA$0`, `CA$250`, `CA$1.5k`).
#[must_use]
pub(crate) fn format_compact_currency(amount: f64, currency: &str) -> String {
    if !amount.is_finite() {
        return "—".to_owned();
    }
    let abs = amount.abs();
    let sign = if amount < 0.0 && abs >= 0.005 {
        "-"
    } else {
        ""
    };
    let magnitude = if abs >= 1_000_000.0 {
        format_trimmed_decimal(abs / 1_000_000.0, 1, "M")
    } else if abs >= 1_000.0 {
        format_trimmed_decimal(abs / 1_000.0, 1, "k")
    } else if abs < 10.0 && (abs - abs.round()).abs() >= 0.005 {
        format!("{abs:.2}")
    } else if (abs - abs.round()).abs() < 0.005 {
        format!("{}", abs.round() as i64)
    } else {
        format!("{abs:.1}")
    };
    let trimmed = currency.trim();
    if trimmed.eq_ignore_ascii_case("CAD") {
        format!("{sign}CA${magnitude}")
    } else if trimmed.eq_ignore_ascii_case("USD") {
        format!("{sign}${magnitude}")
    } else if trimmed.is_empty() {
        format!("{sign}{magnitude}")
    } else {
        format!("{sign}{} {magnitude}", trimmed.to_ascii_uppercase())
    }
}

fn format_trimmed_decimal(value: f64, decimals: usize, suffix: &str) -> String {
    let formatted = format!("{value:.decimals$}");
    let trimmed = formatted.trim_end_matches('0').trim_end_matches('.');
    format!("{trimmed}{suffix}")
}

fn format_thousands_two_decimals(abs: f64) -> String {
    let fixed = format!("{abs:.2}");
    let Some((whole, frac)) = fixed.split_once('.') else {
        return fixed;
    };
    let mut with_commas = String::with_capacity(whole.len() + whole.len() / 3 + 3);
    let len = whole.len();
    for (index, ch) in whole.chars().enumerate() {
        if index > 0 && (len - index).is_multiple_of(3) {
            with_commas.push(',');
        }
        with_commas.push(ch);
    }
    with_commas.push('.');
    with_commas.push_str(frac);
    with_commas
}

/// Format an ISO `YYYY-MM-DD` date compactly for chart axes (`Dec 9`).
#[must_use]
pub(crate) fn format_short_date(iso_date: &str) -> String {
    let trimmed = iso_date.trim();
    let candidate = trimmed.get(..10).unwrap_or(trimmed);
    let Ok(date) = candidate.parse::<Date>() else {
        return trimmed.to_owned();
    };
    let month = match date.month() {
        1 => "Jan",
        2 => "Feb",
        3 => "Mar",
        4 => "Apr",
        5 => "May",
        6 => "Jun",
        7 => "Jul",
        8 => "Aug",
        9 => "Sep",
        10 => "Oct",
        11 => "Nov",
        12 => "Dec",
        _ => return trimmed.to_owned(),
    };
    format!("{month} {}", date.day())
}

/// Format a sorted slice of ISO dates as a concise period subtitle (`Dec 1 – Dec 14`).
#[must_use]
pub(crate) fn format_date_span(sorted_dates: &[String]) -> Option<String> {
    let first = sorted_dates.first()?;
    let last = sorted_dates.last()?;
    if first == last {
        Some(format_short_date(first))
    } else {
        Some(format!(
            "{} – {}",
            format_short_date(first),
            format_short_date(last)
        ))
    }
}

/// Normalize optional Azure date/timestamp strings for table display, mapping empty
/// values and Azure's `"0001-01-01..."` sentinel dates to `"—"`.
#[must_use]
pub(crate) fn normalize_display_date(raw: Option<&str>) -> String {
    let Some(trimmed) = raw.map(str::trim).filter(|value| !value.is_empty()) else {
        return "—".to_owned();
    };
    if trimmed.starts_with("0001-01-01") {
        return "—".to_owned();
    }
    if let Some(date) = trimmed.get(..10)
        && date.parse::<Date>().is_ok()
    {
        return date.to_owned();
    }
    trimmed.to_owned()
}

/// Compact cadence suffix for an Azure Consumption budget time grain.
#[must_use]
pub(crate) fn budget_time_grain_suffix(time_grain: &str) -> &'static str {
    match time_grain.trim().to_ascii_lowercase().as_str() {
        "monthly" => "/ mo",
        "billingmonth" => "/ billing mo",
        "quarterly" => "/ qtr",
        "billingquarter" => "/ billing qtr",
        "annually" => "/ yr",
        "billingannual" => "/ billing yr",
        _ => "",
    }
}

/// Compute honest zero-based human-readable Y-axis ticks spanning `0.0..=top`.
#[must_use]
pub(crate) fn nice_y_ticks(max_value: f64, target_intervals: usize) -> Vec<f64> {
    if !max_value.is_finite() || max_value <= 0.0 {
        return vec![0.0, 1.0];
    }
    let intervals = target_intervals.max(2) as f64;
    let rough_step = max_value / intervals;
    let magnitude = 10_f64.powf(rough_step.log10().floor());
    let normalized = rough_step / magnitude;
    let nice_factor = if normalized <= 1.0 {
        1.0
    } else if normalized <= 2.0 {
        2.0
    } else if normalized <= 2.5 {
        2.5
    } else if normalized <= 5.0 {
        5.0
    } else {
        10.0
    };
    let step = nice_factor * magnitude;
    let top_steps = (max_value / step).ceil().max(1.0) as usize;
    (0..=top_steps).map(|index| (index as f64) * step).collect()
}

/// Parsed ARM resource identity parts derived from a resource ID path.
pub(crate) fn parse_arm_resource_metadata(
    resource_id: &str,
) -> (
    Option<String>,
    Option<String>,
    Option<String>,
    Option<SubscriptionId>,
) {
    let segments: Vec<&str> = resource_id
        .split('/')
        .filter(|segment| !segment.trim().is_empty())
        .collect();
    if segments.is_empty() {
        return (None, None, None, None);
    }

    let mut subscription_id = None;
    let mut resource_group = None;
    let mut provider_index = None;

    for (index, segment) in segments.iter().enumerate() {
        if segment.eq_ignore_ascii_case("subscriptions")
            && let Some(sub) = segments.get(index + 1)
        {
            subscription_id = sub.parse::<SubscriptionId>().ok();
        } else if segment.eq_ignore_ascii_case("resourceGroups")
            && let Some(rg) = segments.get(index + 1)
        {
            resource_group = Some((*rg).to_owned());
        } else if segment.eq_ignore_ascii_case("providers") && provider_index.is_none() {
            provider_index = Some(index);
        }
    }

    let resource_name = segments.last().map(|segment| (*segment).to_owned());
    let resource_type = provider_index.and_then(|start| {
        let provider = segments.get(start + 1)?;
        let rest = segments.get(start + 2..)?;
        if rest.is_empty() {
            return None;
        }
        let mut type_parts = vec![provider.to_ascii_lowercase()];
        let mut index = 0;
        while index < rest.len() {
            type_parts.push(rest[index].to_ascii_lowercase());
            index += 2;
        }
        Some(type_parts.join("/"))
    });

    (
        resource_name,
        resource_type,
        resource_group,
        subscription_id,
    )
}

/// Build an [`AzureResourceGroupId`] from an optional subscription ID and resource group name.
#[must_use]
pub(crate) fn build_resource_group_id(
    subscription_id: Option<SubscriptionId>,
    resource_group: Option<&str>,
) -> Option<AzureResourceGroupId> {
    let subscription_id = subscription_id?;
    let name = resource_group?.trim();
    if name.is_empty() {
        return None;
    }
    let validated = AzureResourceGroupName::try_new(name).ok()?;
    Some(AzureResourceGroupId::new(subscription_id, validated))
}
