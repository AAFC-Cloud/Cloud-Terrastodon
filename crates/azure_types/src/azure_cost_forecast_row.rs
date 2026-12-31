use crate::ArbitraryJson;
use crate::AzureCostForecastResult;
use crate::CostManagementQueryColumn;
use crate::CostManagementQueryResult;
use crate::cost_management_row_parsing::arbitrary_currency;
use crate::cost_management_row_parsing::arbitrary_finite_amount;
use crate::cost_management_row_parsing::arbitrary_usage_date;
use crate::cost_management_row_parsing::normalize_usage_date;
use crate::cost_management_row_parsing::parse_optional_f64;
use crate::cost_management_row_parsing::parse_optional_string;
use arbitrary::Arbitrary;
use arbitrary::Unstructured;
use eyre::Result;
use eyre::WrapErr;
use facet::Facet;
use facet_value::Value;

/// A typed row projected from an Azure Cost Management Forecast response.
///
/// Official reference:
/// [Forecast - Usage (2023-11-01) `ForecastResult`](https://learn.microsoft.com/en-us/rest/api/cost-management/forecast/usage?view=rest-cost-management-2023-11-01#forecastresult).
#[derive(Debug, Clone, PartialEq, Facet)]
pub struct AzureCostForecastRow {
    pub cost: f64,
    pub currency: String,
    pub usage_date: Option<String>,
    /// Typically `"Actual"` or `"Forecast"` when `includeActualCost` is requested.
    pub cost_status: Option<String>,
    pub confidence_lower: Option<f64>,
    pub confidence_upper: Option<f64>,
}

impl AzureCostForecastRow {
    /// Project rows from an [`AzureCostForecastResult`].
    pub fn from_forecast_result(result: &AzureCostForecastResult) -> Result<Vec<Self>> {
        Self::from_columns_and_rows(&result.properties.columns, &result.properties.rows)
    }

    /// Project rows from a [`CostManagementQueryResult`].
    pub fn from_query_result(result: &CostManagementQueryResult) -> Result<Vec<Self>> {
        Self::from_columns_and_rows(&result.properties.columns, &result.properties.rows)
    }

    /// Project positional column-indexed forecast `rows` JSON arrays into typed records.
    pub fn from_columns_and_rows(
        columns: &[CostManagementQueryColumn],
        rows: &[ArbitraryJson],
    ) -> Result<Vec<Self>> {
        let mut parsed_rows = Vec::with_capacity(rows.len());
        for (row_index, raw_row) in rows.iter().enumerate() {
            let cells: Vec<Value> = facet_json::from_str(raw_row.as_ref()).wrap_err_with(|| {
                format!("parsing Cost Management forecast row {row_index} as JSON array")
            })?;

            let mut cost = 0.0_f64;
            let mut currency = String::new();
            let mut usage_date = None;
            let mut cost_status = None;
            let mut confidence_lower = None;
            let mut confidence_upper = None;

            for (column_index, column) in columns.iter().enumerate() {
                let Some(cell) = cells.get(column_index) else {
                    continue;
                };
                match column.name.to_ascii_lowercase().as_str() {
                    "cost" | "pretaxcost" | "costusd" | "pretaxcostusd" => {
                        if let Some(value) = parse_optional_f64(cell).wrap_err_with(|| {
                            format!(
                                "parsing forecast cost column {:?} in row {row_index}",
                                column.name
                            )
                        })? {
                            cost = value;
                        }
                    }
                    "currency" => {
                        if let Some(value) = parse_optional_string(cell) {
                            currency = value;
                        }
                    }
                    "usagedate" | "billingmonth" => {
                        usage_date = normalize_usage_date(cell).wrap_err_with(|| {
                            format!(
                                "parsing forecast date column {:?} in row {row_index}",
                                column.name
                            )
                        })?;
                    }
                    "coststatus" => {
                        cost_status = parse_optional_string(cell);
                    }
                    "confidencelowerbound" | "confidencebandlowerbound" => {
                        confidence_lower = parse_optional_f64(cell).wrap_err_with(|| {
                            format!(
                                "parsing forecast lower confidence column {:?} in row {row_index}",
                                column.name
                            )
                        })?;
                    }
                    "confidenceupperbound" | "confidencebandupperbound" => {
                        confidence_upper = parse_optional_f64(cell).wrap_err_with(|| {
                            format!(
                                "parsing forecast upper confidence column {:?} in row {row_index}",
                                column.name
                            )
                        })?;
                    }
                    _ => {}
                }
            }

            parsed_rows.push(Self {
                cost,
                currency,
                usage_date,
                cost_status,
                confidence_lower,
                confidence_upper,
            });
        }
        Ok(parsed_rows)
    }
}

impl<'a> Arbitrary<'a> for AzureCostForecastRow {
    fn arbitrary(u: &mut Unstructured<'a>) -> arbitrary::Result<Self> {
        let cost = arbitrary_finite_amount(u)?;
        let spread = arbitrary_finite_amount(u)? * 0.1;
        let has_bounds: bool = u.arbitrary()?;
        Ok(Self {
            cost,
            currency: arbitrary_currency(u)?,
            usage_date: if u.arbitrary()? {
                Some(arbitrary_usage_date(u)?)
            } else {
                None
            },
            cost_status: Some(if u.arbitrary()? {
                "Actual".to_owned()
            } else {
                "Forecast".to_owned()
            }),
            confidence_lower: has_bounds.then_some((cost - spread).max(0.0)),
            confidence_upper: has_bounds.then_some(cost + spread),
        })
    }
}

cloud_terrastodon_registry::register_thing!(AzureCostForecastRow);
cloud_terrastodon_registry::register_arbitrary!(AzureCostForecastRow);

#[cfg(test)]
mod tests {
    use super::*;

    fn col(name: &str, kind: &str) -> CostManagementQueryColumn {
        CostManagementQueryColumn {
            name: name.to_owned(),
            kind: kind.to_owned(),
        }
    }

    fn json_row(raw: &str) -> ArbitraryJson {
        facet_json::from_str(raw).unwrap()
    }

    #[test]
    fn parses_actual_and_forecast_rows_with_confidence_bounds() -> Result<()> {
        let columns = vec![
            col("Cost", "Number"),
            col("UsageDate", "Number"),
            col("CostStatus", "String"),
            col("ConfidenceLowerBound", "Number"),
            col("ConfidenceUpperBound", "Number"),
            col("Currency", "String"),
        ];
        let raw_rows = vec![
            json_row(r#"[120.5, 20261201, "Actual", null, null, "USD"]"#),
            json_row(r#"[145.25, 20261202, "Forecast", 130.0, 160.5, "USD"]"#),
        ];

        let rows = AzureCostForecastRow::from_columns_and_rows(&columns, &raw_rows)?;
        assert_eq!(rows.len(), 2);
        assert_eq!(rows[0].cost_status.as_deref(), Some("Actual"));
        assert_eq!(rows[0].confidence_lower, None);
        assert_eq!(rows[0].usage_date.as_deref(), Some("2026-12-01"));

        assert_eq!(rows[1].cost_status.as_deref(), Some("Forecast"));
        assert_eq!(rows[1].confidence_lower, Some(130.0));
        assert_eq!(rows[1].confidence_upper, Some(160.5));
        assert_eq!(rows[1].currency, "USD");
        Ok(())
    }
}
