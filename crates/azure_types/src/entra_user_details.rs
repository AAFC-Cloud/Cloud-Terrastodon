use crate::EntraOnPremisesExtensionAttributes;
use crate::EntraUser;
use crate::EntraUserCreationType;
use crate::EntraUserIdentity;
use crate::EntraUserType;
use crate::UserPrincipalName;
use arbitrary::Arbitrary;
use facet::Facet;
use jiff::Timestamp;
use url::Url;

/// Extended directory properties for one [Microsoft Graph v1.0 user](https://learn.microsoft.com/en-us/graph/api/resources/user?view=graph-rest-1.0#properties).
///
/// Object IDs are local to the resource tenant. Sign-in identities, proxy
/// addresses, and directory sync identifiers let an operator inspect which
/// associations Graph actually exposes for that object.
#[derive(Debug, Clone, PartialEq, Eq, Arbitrary, Facet)]
#[facet(rename_all = "camelCase")]
#[cfg_attr(debug_assertions, facet(deny_unknown_fields))]
pub struct EntraUserDetails {
    #[facet(rename = "@odata.context")]
    #[arbitrary(default)]
    pub context: Option<Url>,
    #[facet(rename = "@odata.type")]
    pub odata_type: Option<String>,
    #[facet(flatten)]
    pub profile: EntraUser,
    pub user_type: Option<EntraUserType>,
    pub creation_type: Option<EntraUserCreationType>,
    pub created_date_time: Option<Timestamp>,
    pub identities: Vec<EntraUserIdentity>,
    /// Addresses such as `SMTP:person@example.test` or `X500:/o=example/...`.
    pub proxy_addresses: Vec<String>,
    pub mail_nickname: Option<String>,
    pub company_name: Option<String>,
    pub department: Option<String>,
    pub employee_id: Option<String>,
    pub employee_type: Option<String>,
    pub employee_hire_date: Option<Timestamp>,
    pub city: Option<String>,
    pub state: Option<String>,
    pub country: Option<String>,
    pub postal_code: Option<String>,
    pub street_address: Option<String>,
    pub usage_location: Option<String>,
    pub on_premises_sync_enabled: Option<bool>,
    pub on_premises_last_sync_date_time: Option<Timestamp>,
    pub on_premises_immutable_id: Option<String>,
    pub on_premises_distinguished_name: Option<String>,
    pub on_premises_domain_name: Option<String>,
    pub on_premises_extension_attributes: Option<EntraOnPremisesExtensionAttributes>,
    pub on_premises_sam_account_name: Option<String>,
    pub on_premises_security_identifier: Option<String>,
    pub on_premises_user_principal_name: Option<UserPrincipalName>,
    pub security_identifier: Option<String>,
}

impl EntraUserDetails {
    /// Graph requires an explicit `$select` for these directory properties.
    pub const ADDITIONAL_SELECT: &str = "userType,creationType,createdDateTime,identities,proxyAddresses,mailNickname,companyName,department,employeeId,employeeType,employeeHireDate,city,state,country,postalCode,streetAddress,usageLocation,onPremisesSyncEnabled,onPremisesLastSyncDateTime,onPremisesImmutableId,onPremisesDistinguishedName,onPremisesDomainName,onPremisesExtensionAttributes,onPremisesSamAccountName,onPremisesSecurityIdentifier,onPremisesUserPrincipalName,securityIdentifier";
}

cloud_terrastodon_registry::register_thing!(EntraUserDetails);
cloud_terrastodon_registry::register_arbitrary!(EntraUserDetails);

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeSet;

    #[test]
    fn list_includes_account_status_without_duplicating_detail_fields() {
        let mut fields = EntraUser::SELECT.split(',').collect::<BTreeSet<_>>();
        assert!(fields.contains("accountEnabled"));
        for field in EntraUserDetails::ADDITIONAL_SELECT.split(',') {
            assert!(fields.insert(field), "duplicate Graph selection: {field}");
        }
    }

    #[test]
    fn retains_guest_sign_in_and_mail_evidence_with_the_local_object_id() -> eyre::Result<()> {
        let details: EntraUserDetails = facet_json::from_str(
            r#"{
                "@odata.context": "https://graph.microsoft.com/v1.0/$metadata#users/$entity",
                "businessPhones": [],
                "displayName": "Guest user",
                "externalUserState": "Accepted",
                "id": "12345678-1234-1234-1234-123456789abc",
                "mail": "separate.mail@example.test",
                "otherMails": ["alternate@example.test"],
                "userPrincipalName": "guest_home.test#EXT#@resource.test",
                "userType": "Guest",
                "creationType": "Invitation",
                "identities": [
                    {"signInType":"federated","issuer":"home.test","issuerAssignedId":"guest@home.test"}
                ],
                "proxyAddresses": ["SMTP:guest@home.test"],
                "onPremisesExtensionAttributes": {"extensionAttribute3":"external-reference"},
                "onPremisesSyncEnabled": false
            }"#,
        )?;
        assert_eq!(details.user_type, Some(EntraUserType::Guest));
        assert_eq!(details.profile.account_enabled, None);
        assert_eq!(details.identities[0].issuer, "home.test");
        assert_eq!(details.identities[0].issuer_assigned_id, "guest@home.test");
        assert_eq!(details.profile.other_mails, ["alternate@example.test"]);
        assert_ne!(
            details.profile.user_principal_name.as_str(),
            details.identities[0].issuer_assigned_id
        );
        assert!(details.on_premises_immutable_id.is_none());
        assert_eq!(
            details
                .on_premises_extension_attributes
                .and_then(|attributes| attributes.extension_attribute3)
                .as_deref(),
            Some("external-reference")
        );
        Ok(())
    }
}
