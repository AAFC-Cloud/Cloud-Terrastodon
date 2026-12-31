use crate::ArbitraryJson;
use arbitrary::Arbitrary;
use facet::Facet;

/// Properties of an Azure Billing account.
///
/// Official reference:
/// [Billing Accounts - List (2024-04-01) `BillingAccountProperties`](https://learn.microsoft.com/en-us/rest/api/billing/billing-accounts/list?view=rest-billing-2024-04-01#billingaccountproperties).
#[derive(Debug, Clone, Default, PartialEq, Eq, Arbitrary, Facet)]
#[facet(rename_all = "camelCase")]
#[cfg_attr(debug_assertions, facet(deny_unknown_fields))]
pub struct AzureBillingAccountProperties {
    #[facet(default)]
    pub account_status: Option<String>,
    #[facet(default)]
    pub account_status_reason_code: Option<String>,
    #[facet(default)]
    pub account_sub_type: Option<String>,
    #[facet(default)]
    pub account_type: Option<String>,
    #[facet(default)]
    pub agreement_type: Option<String>,
    #[facet(default)]
    pub billing_relationship_types: Option<Vec<String>>,
    #[facet(default)]
    pub display_name: Option<String>,
    #[facet(default)]
    pub enrollment_details: Option<ArbitraryJson>,
    #[facet(default)]
    pub has_no_billing_profiles: Option<bool>,
    #[facet(default)]
    pub has_read_access: Option<bool>,
    #[facet(default)]
    pub notification_email_address: Option<String>,
    #[facet(default)]
    pub primary_billing_tenant_id: Option<String>,
    #[facet(default)]
    pub provisioning_state: Option<String>,
    #[facet(default)]
    pub qualifications: Option<Vec<String>>,
    #[facet(default)]
    pub registration_number: Option<ArbitraryJson>,
    #[facet(default)]
    pub sold_to: Option<ArbitraryJson>,
    #[facet(default)]
    pub tax_ids: Option<Vec<ArbitraryJson>>,
}

cloud_terrastodon_registry::register_thing!(AzureBillingAccountProperties);
cloud_terrastodon_registry::register_arbitrary!(AzureBillingAccountProperties);
