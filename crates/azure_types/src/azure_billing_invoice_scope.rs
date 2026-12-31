use crate::SubscriptionId;
use arbitrary::Arbitrary;
use arbitrary::Unstructured;
use facet::Facet;
use std::fmt;

/// Target scope for listing Azure Billing invoices.
///
/// Official references:
/// - [Invoices - List By Billing Account (2024-04-01)](https://learn.microsoft.com/en-us/rest/api/billing/invoices/list-by-billing-account?view=rest-billing-2024-04-01)
/// - [Invoices - List By Billing Subscription (2024-04-01)](https://learn.microsoft.com/en-us/rest/api/billing/invoices/list-by-billing-subscription?view=rest-billing-2024-04-01)
#[derive(Debug, Clone, PartialEq, Eq, Hash, Facet)]
#[repr(C)]
pub enum AzureBillingInvoiceScope {
    /// List invoices for a specific billing account name/ID.
    BillingAccount(String),
    /// List invoices for a specific Azure subscription ID.
    Subscription(SubscriptionId),
}

impl<'a> Arbitrary<'a> for AzureBillingInvoiceScope {
    fn arbitrary(u: &mut Unstructured<'a>) -> arbitrary::Result<Self> {
        if u.arbitrary()? {
            Ok(Self::BillingAccount(format!(
                "billing-account-{}",
                u.int_in_range(1..=999u16)?
            )))
        } else {
            Ok(Self::Subscription(u.arbitrary()?))
        }
    }
}

impl fmt::Display for AzureBillingInvoiceScope {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::BillingAccount(account) => {
                write!(f, "/providers/Microsoft.Billing/billingAccounts/{account}")
            }
            Self::Subscription(subscription_id) => write!(f, "/subscriptions/{subscription_id}"),
        }
    }
}

cloud_terrastodon_registry::register_thing!(AzureBillingInvoiceScope);
cloud_terrastodon_registry::register_arbitrary!(AzureBillingInvoiceScope);
