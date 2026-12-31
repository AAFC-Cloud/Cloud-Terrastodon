use crate::VecDefaultNullProxy;
use arbitrary::Arbitrary;
use arbitrary::Unstructured;
use facet::Facet;

/// Alert notification rule attached to an Azure Consumption budget.
///
/// Official reference:
/// [Budgets - List (2023-05-01) `Notification`](https://learn.microsoft.com/en-us/rest/api/consumption/budgets/list?view=rest-consumption-2023-05-01#notification).
#[derive(Debug, Clone, PartialEq, Facet)]
#[facet(rename_all = "camelCase")]
#[cfg_attr(debug_assertions, facet(deny_unknown_fields))]
pub struct AzureBudgetNotification {
    pub enabled: bool,
    pub operator: String,
    pub threshold: f64,
    #[facet(default, proxy = VecDefaultNullProxy<String>)]
    pub contact_emails: Vec<String>,
    #[facet(default, proxy = VecDefaultNullProxy<String>)]
    pub contact_roles: Vec<String>,
    #[facet(default, proxy = VecDefaultNullProxy<String>)]
    pub contact_groups: Vec<String>,
    #[facet(default)]
    pub threshold_type: Option<String>,
    #[facet(default)]
    pub locale: Option<String>,
    #[facet(default)]
    pub frequency: Option<String>,
}

impl<'a> Arbitrary<'a> for AzureBudgetNotification {
    fn arbitrary(u: &mut Unstructured<'a>) -> arbitrary::Result<Self> {
        const OPERATORS: &[&str] = &["EqualTo", "GreaterThan", "GreaterThanOrEqualTo"];
        const THRESHOLD_TYPES: &[&str] = &["Actual", "Forecasted"];
        let threshold = f64::from(u.int_in_range(10..=200u16)?);
        Ok(Self {
            enabled: u.arbitrary()?,
            operator: (*u.choose(OPERATORS)?).to_owned(),
            threshold,
            contact_emails: if u.arbitrary()? {
                vec!["finops@example.invalid".to_owned()]
            } else {
                Vec::new()
            },
            contact_roles: Vec::new(),
            contact_groups: Vec::new(),
            threshold_type: Some((*u.choose(THRESHOLD_TYPES)?).to_owned()),
            locale: Some("en-us".to_owned()),
            frequency: None,
        })
    }
}

cloud_terrastodon_registry::register_thing!(AzureBudgetNotification);
cloud_terrastodon_registry::register_arbitrary!(AzureBudgetNotification);
