use crate::ArbitraryJson;
use crate::CostManagementQueryColumn;
use crate::CostManagementQueryResult;
use crate::cost_management_row_parsing::arbitrary_currency;
use crate::cost_management_row_parsing::arbitrary_finite_amount;
use crate::cost_management_row_parsing::arbitrary_usage_date;
use crate::cost_management_row_parsing::extract_resource_name;
use crate::cost_management_row_parsing::normalize_usage_date;
use crate::cost_management_row_parsing::parse_optional_f64;
use crate::cost_management_row_parsing::parse_optional_string;
use arbitrary::Arbitrary;
use arbitrary::Unstructured;
use eyre::Result;
use eyre::WrapErr;
use facet::Facet;
use facet_value::Value;

/// A typed row projected from an Azure Cost Management tabular query response.
///
/// Official reference:
/// [Cost Management Query - Usage (2023-11-01) `QueryResult`](https://learn.microsoft.com/en-us/rest/api/cost-management/query/usage?view=rest-cost-management-2023-11-01#queryresult).
#[derive(Debug, Clone, PartialEq, Facet)]
pub struct AzureCostRow {
    pub cost: f64,
    pub currency: String,
    pub usage_date: Option<String>,
    pub resource_id: Option<String>,
    pub resource_name: Option<String>,
    pub resource_type: Option<String>,
    pub location: Option<String>,
    pub resource_group: Option<String>,
    pub service_name: Option<String>,
    pub service_tier: Option<String>,
    pub meter: Option<String>,
    pub subscription_id: Option<String>,
    pub charge_type: Option<String>,
}

impl AzureCostRow {
    /// Project Azure's positional column-indexed `rows` JSON arrays into typed [`AzureCostRow`] records.
    pub fn from_query_result(result: &CostManagementQueryResult) -> Result<Vec<Self>> {
        Self::from_columns_and_rows(&result.properties.columns, &result.properties.rows)
    }

    /// Project a slice of Cost Management columns and JSON array rows into typed [`AzureCostRow`] records.
    pub fn from_columns_and_rows(
        columns: &[CostManagementQueryColumn],
        rows: &[ArbitraryJson],
    ) -> Result<Vec<Self>> {
        let mut parsed_rows = Vec::with_capacity(rows.len());
        for (row_index, raw_row) in rows.iter().enumerate() {
            let cells: Vec<Value> = facet_json::from_str(raw_row.as_ref()).wrap_err_with(|| {
                format!("parsing Cost Management query row {row_index} as JSON array")
            })?;

            let mut cost = 0.0_f64;
            let mut currency = String::new();
            let mut usage_date = None;
            let mut resource_id = None;
            let mut resource_name = None;
            let mut resource_type = None;
            let mut location = None;
            let mut resource_group = None;
            let mut service_name = None;
            let mut service_tier = None;
            let mut meter = None;
            let mut meter_category = None;
            let mut subscription_id = None;
            let mut charge_type = None;

            for (column_index, column) in columns.iter().enumerate() {
                let Some(cell) = cells.get(column_index) else {
                    continue;
                };
                match column.name.to_ascii_lowercase().as_str() {
                    "cost" | "pretaxcost" | "costusd" | "pretaxcostusd" => {
                        if let Some(value) = parse_optional_f64(cell).wrap_err_with(|| {
                            format!("parsing cost column {:?} in row {row_index}", column.name)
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
                            format!("parsing date column {:?} in row {row_index}", column.name)
                        })?;
                    }
                    "resourceid" => {
                        resource_id = parse_optional_string(cell);
                    }
                    "resourcename" => {
                        resource_name = parse_optional_string(cell);
                    }
                    "resourcetype" => {
                        resource_type = parse_optional_string(cell);
                    }
                    "resourcelocation" | "location" => {
                        location = parse_optional_string(cell);
                    }
                    "resourcegroupname" | "resourcegroup" => {
                        resource_group = parse_optional_string(cell);
                    }
                    "servicename" => {
                        service_name = parse_optional_string(cell);
                    }
                    "servicetier" => {
                        service_tier = parse_optional_string(cell);
                    }
                    "meter" => {
                        meter = parse_optional_string(cell);
                    }
                    "metercategory" => {
                        meter_category = parse_optional_string(cell);
                    }
                    "subscriptionid" => {
                        subscription_id = parse_optional_string(cell);
                    }
                    "chargetype" => {
                        charge_type = parse_optional_string(cell);
                    }
                    _ => {}
                }
            }

            if resource_name.is_none()
                && let Some(id) = resource_id.as_deref()
            {
                resource_name = extract_resource_name(id);
            }
            if meter.is_none() {
                meter = meter_category;
            }

            parsed_rows.push(Self {
                cost,
                currency,
                usage_date,
                resource_id,
                resource_name,
                resource_type,
                location,
                resource_group,
                service_name,
                service_tier,
                meter,
                subscription_id,
                charge_type,
            });
        }
        Ok(parsed_rows)
    }
}

impl<'a> Arbitrary<'a> for AzureCostRow {
    fn arbitrary(u: &mut Unstructured<'a>) -> arbitrary::Result<Self> {
        let resource_name = if u.arbitrary()? {
            Some(format!("resource-{}", u.int_in_range(1..=999u16)?))
        } else {
            None
        };
        let resource_group = if u.arbitrary()? {
            Some(format!("rg-{}", u.int_in_range(1..=99u8)?))
        } else {
            None
        };
        let subscription_id = if u.arbitrary()? {
            Some(uuid::Uuid::arbitrary(u)?.to_string())
        } else {
            None
        };
        let resource_id = match (&subscription_id, &resource_group, &resource_name) {
            (Some(sub), Some(rg), Some(name)) => Some(format!(
                "/subscriptions/{sub}/resourceGroups/{rg}/providers/Microsoft.Compute/virtualMachines/{name}"
            )),
            _ => None,
        };
        Ok(Self {
            cost: arbitrary_finite_amount(u)?,
            currency: arbitrary_currency(u)?,
            usage_date: if u.arbitrary()? {
                Some(arbitrary_usage_date(u)?)
            } else {
                None
            },
            resource_id,
            resource_name,
            resource_type: if u.arbitrary()? {
                Some("microsoft.compute/virtualmachines".to_owned())
            } else {
                None
            },
            location: if u.arbitrary()? {
                Some("canadacentral".to_owned())
            } else {
                None
            },
            resource_group,
            service_name: if u.arbitrary()? {
                Some("Virtual Machines".to_owned())
            } else {
                None
            },
            service_tier: if u.arbitrary()? {
                Some("Standard".to_owned())
            } else {
                None
            },
            meter: if u.arbitrary()? {
                Some("D2s v3".to_owned())
            } else {
                None
            },
            subscription_id,
            charge_type: if u.arbitrary()? {
                Some("Usage".to_owned())
            } else {
                None
            },
        })
    }
}

cloud_terrastodon_registry::register_thing!(AzureCostRow);
cloud_terrastodon_registry::register_arbitrary!(AzureCostRow);

#[cfg(test)]
mod tests {
    use super::*;
    use crate::CostManagementQueryResultProperties;
    use uuid::Uuid;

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
    fn parses_integer_usage_date_pretax_cost_and_resource_leaf_name() -> Result<()> {
        let result = CostManagementQueryResult {
            e_tag: None,
            id: "/subscriptions/00000000-0000-0000-0000-000000000000/providers/Microsoft.CostManagement/query/1".to_owned(),
            location: None,
            name: Uuid::nil(),
            sku: None,
            tags: None,
            kind: "Microsoft.CostManagement/query".to_owned(),
            properties: CostManagementQueryResultProperties {
                next_link: None,
                columns: vec![
                    col("PreTaxCost", "Number"),
                    col("UsageDate", "Number"),
                    col("ResourceId", "String"),
                    col("ResourceGroupName", "String"),
                    col("ServiceName", "String"),
                    col("ResourceLocation", "String"),
                    col("Currency", "String"),
                ],
                rows: vec![json_row(
                    r#"[42.75, 20261229, "/subscriptions/11111111-1111-1111-1111-111111111111/resourceGroups/prod-rg/providers/Microsoft.Storage/storageAccounts/acct01", "prod-rg", "Storage", "canadacentral", "USD"]"#,
                )],
            },
        };

        let rows = AzureCostRow::from_query_result(&result)?;
        assert_eq!(rows.len(), 1);
        let row = &rows[0];
        assert!((row.cost - 42.75).abs() < f64::EPSILON);
        assert_eq!(row.currency, "USD");
        assert_eq!(row.usage_date.as_deref(), Some("2026-12-29"));
        assert_eq!(row.resource_name.as_deref(), Some("acct01"));
        assert_eq!(row.resource_group.as_deref(), Some("prod-rg"));
        assert_eq!(row.service_name.as_deref(), Some("Storage"));
        assert_eq!(row.location.as_deref(), Some("canadacentral"));
        Ok(())
    }

    #[test]
    fn parses_iso_dates_cost_usd_null_cells_and_meter_category_fallback() -> Result<()> {
        let columns = vec![
            col("CostUSD", "Number"),
            col("UsageDate", "String"),
            col("ResourceGroupName", "String"),
            col("MeterCategory", "String"),
            col("ChargeType", "String"),
            col("SubscriptionId", "String"),
            col("Currency", "String"),
        ];
        let raw_rows = vec![
            json_row(
                r#"[19.5, "2026-12-01T00:00:00Z", null, "Virtual Machines", "Usage", "22222222-2222-2222-2222-222222222222", "USD"]"#,
            ),
            json_row(
                r#"[0, "2026-12-02", "", "Networking", "Purchase", "22222222-2222-2222-2222-222222222222", "EUR"]"#,
            ),
        ];

        let rows = AzureCostRow::from_columns_and_rows(&columns, &raw_rows)?;
        assert_eq!(rows.len(), 2);
        assert_eq!(rows[0].usage_date.as_deref(), Some("2026-12-01"));
        assert_eq!(rows[0].resource_group, None);
        assert_eq!(rows[0].meter.as_deref(), Some("Virtual Machines"));
        assert_eq!(rows[0].charge_type.as_deref(), Some("Usage"));
        assert_eq!(
            rows[0].subscription_id.as_deref(),
            Some("22222222-2222-2222-2222-222222222222")
        );
        assert_eq!(rows[1].usage_date.as_deref(), Some("2026-12-02"));
        assert_eq!(rows[1].resource_group, None);
        assert_eq!(rows[1].currency, "EUR");
        Ok(())
    }

    #[test]
    fn rejects_invalid_usage_date_integer_and_non_numeric_cost() {
        let bad_date_cols = vec![col("Cost", "Number"), col("UsageDate", "Number")];
        let bad_date_rows = vec![json_row(r#"[10.0, 20261399]"#)];
        assert!(AzureCostRow::from_columns_and_rows(&bad_date_cols, &bad_date_rows).is_err());

        let bad_cost_cols = vec![col("Cost", "Number")];
        let bad_cost_rows = vec![json_row(r#"["not-a-number"]"#)];
        assert!(AzureCostRow::from_columns_and_rows(&bad_cost_cols, &bad_cost_rows).is_err());
    }

    #[test]
    fn arbitrary_cost_row_is_finite_and_json_serializable() -> Result<()> {
        let bytes = [42u8; 256];
        let mut unstructured = Unstructured::new(&bytes);
        let row = AzureCostRow::arbitrary(&mut unstructured)?;
        assert!(row.cost.is_finite());
        let json = facet_json::to_string(&row)?;
        let decoded: AzureCostRow = facet_json::from_str(&json)?;
        assert_eq!(decoded, row);
        Ok(())
    }
}
