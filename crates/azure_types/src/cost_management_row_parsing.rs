use arbitrary::Unstructured;
use eyre::Result;
use eyre::bail;
use facet_value::Value;

/// Parse a JSON cell as a finite `f64`, accepting numeric values and numeric strings.
pub(crate) fn parse_optional_f64(value: &Value) -> Result<Option<f64>> {
    if value.is_null() {
        return Ok(None);
    }
    if let Some(number) = value.as_number() {
        if let Some(float) = number.to_f64() {
            if float.is_finite() {
                return Ok(Some(float));
            }
            bail!("Cost Management numeric cell is not finite");
        }
        if let Some(int) = number.to_i64() {
            return Ok(Some(int as f64));
        }
        if let Some(uint) = number.to_u64() {
            return Ok(Some(uint as f64));
        }
    }
    if let Some(text) = value.as_string() {
        let trimmed = text.as_str().trim();
        if trimmed.is_empty() {
            return Ok(None);
        }
        let parsed: f64 = trimmed
            .parse()
            .map_err(|error| eyre::eyre!("parsing Cost Management number {trimmed:?}: {error}"))?;
        if !parsed.is_finite() {
            bail!("Cost Management numeric cell {trimmed:?} is not finite");
        }
        return Ok(Some(parsed));
    }
    bail!("expected numeric Cost Management cell, found {value:?}");
}

/// Extract a non-empty string representation from a JSON cell.
pub(crate) fn parse_optional_string(value: &Value) -> Option<String> {
    if value.is_null() {
        return None;
    }
    if let Some(text) = value.as_string() {
        let trimmed = text.as_str().trim();
        return (!trimmed.is_empty()).then(|| trimmed.to_owned());
    }
    if let Some(number) = value.as_number() {
        if let Some(int) = number.to_i64() {
            return Some(int.to_string());
        }
        if let Some(uint) = number.to_u64() {
            return Some(uint.to_string());
        }
        if let Some(float) = number.to_f64() {
            return Some(float.to_string());
        }
    }
    None
}

/// Normalize an Azure Cost Management `UsageDate` cell into `YYYY-MM-DD`.
///
/// Azure returns integer `YYYYMMDD` values such as `20261229` for daily queries,
/// and ISO 8601 date or timestamp strings such as `"2026-12-29T00:00:00"` or
/// `"2026-12-29"` for monthly or forecast responses.
pub(crate) fn normalize_usage_date(value: &Value) -> Result<Option<String>> {
    if value.is_null() {
        return Ok(None);
    }
    if let Some(number) = value.as_number() {
        let raw = if let Some(int) = number.to_i64() {
            int
        } else if let Some(float) = number.to_f64() {
            if !float.is_finite() || float.fract() != 0.0 {
                bail!("invalid Cost Management numeric UsageDate: {float}");
            }
            float as i64
        } else {
            bail!("unsupported Cost Management numeric UsageDate");
        };
        return format_yyyymmdd_integer(raw).map(Some);
    }
    if let Some(text) = value.as_string() {
        let trimmed = text.as_str().trim();
        if trimmed.is_empty() {
            return Ok(None);
        }
        if trimmed.len() == 8 && trimmed.bytes().all(|byte| byte.is_ascii_digit()) {
            let parsed: i64 = trimmed.parse()?;
            return format_yyyymmdd_integer(parsed).map(Some);
        }
        if let Some(prefix) = trimmed.get(..10)
            && is_iso_date_prefix(prefix)
            && (trimmed.len() == 10 || matches!(trimmed.as_bytes()[10], b'T' | b' '))
        {
            return Ok(Some(prefix.to_owned()));
        }
        return Ok(Some(trimmed.to_owned()));
    }
    bail!("expected integer or string for Cost Management UsageDate, found {value:?}");
}

fn format_yyyymmdd_integer(value: i64) -> Result<String> {
    if !(10_000_101..=99_991_231).contains(&value) {
        bail!("Cost Management UsageDate integer out of YYYYMMDD range: {value}");
    }
    let year = value / 10_000;
    let month = (value / 100) % 100;
    let day = value % 100;
    if !(1..=12).contains(&month) || !(1..=31).contains(&day) {
        bail!("Cost Management UsageDate integer is not a valid calendar date: {value}");
    }
    Ok(format!("{year:04}-{month:02}-{day:02}"))
}

fn is_iso_date_prefix(prefix: &str) -> bool {
    let bytes = prefix.as_bytes();
    bytes.len() == 10
        && bytes[4] == b'-'
        && bytes[7] == b'-'
        && bytes[0..4].iter().all(u8::is_ascii_digit)
        && bytes[5..7].iter().all(u8::is_ascii_digit)
        && bytes[8..10].iter().all(u8::is_ascii_digit)
}

/// Extract the leaf resource name from an ARM resource ID path.
pub(crate) fn extract_resource_name(resource_id: &str) -> Option<String> {
    resource_id
        .rsplit('/')
        .find(|segment| !segment.trim().is_empty())
        .map(str::to_owned)
}

/// Generate a finite, realistic monetary amount for offline `Arbitrary` fixtures.
pub(crate) fn arbitrary_finite_amount(u: &mut Unstructured<'_>) -> arbitrary::Result<f64> {
    let cents: u32 = u.int_in_range(0..=5_000_000)?;
    Ok(f64::from(cents) / 100.0)
}

/// Generate a realistic ISO-4217 currency code for offline `Arbitrary` fixtures.
pub(crate) fn arbitrary_currency(u: &mut Unstructured<'_>) -> arbitrary::Result<String> {
    const CURRENCIES: &[&str] = &["USD", "EUR", "CAD", "GBP", "AUD"];
    Ok((*u.choose(CURRENCIES)?).to_owned())
}

/// Generate a valid `YYYY-MM-DD` usage date string for offline `Arbitrary` fixtures.
pub(crate) fn arbitrary_usage_date(u: &mut Unstructured<'_>) -> arbitrary::Result<String> {
    let year = u.int_in_range(2024..=2027)?;
    let month = u.int_in_range(1..=12)?;
    let day = u.int_in_range(1..=28)?;
    Ok(format!("{year:04}-{month:02}-{day:02}"))
}
