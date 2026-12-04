use crate::EntraDirectoryObjectUser;
use crate::UserPrincipalName;
use facet::Facet;

/// The [Microsoft Graph user fields](https://learn.microsoft.com/en-us/graph/api/resources/user?view=graph-rest-1.0#properties)
/// selected for an address lookup.
#[derive(Debug, Facet)]
#[cfg_attr(debug_assertions, facet(deny_unknown_fields))]
pub struct EntraUserAddressCandidate {
    #[facet(flatten)]
    pub user: EntraDirectoryObjectUser,
    #[facet(rename = "otherMails")]
    pub other_mails: Option<Vec<String>>,
    #[facet(rename = "proxyAddresses")]
    pub proxy_addresses: Option<Vec<String>>,
}

impl EntraUserAddressCandidate {
    /// Check for an exact address on the profile or in its documented B2B UPN.
    pub fn matches_address(&self, address: &UserPrincipalName) -> bool {
        let key = address.comparison_key();
        if self
            .user
            .mail
            .iter()
            .chain(self.other_mails.iter().flatten())
            .any(|mail| mail.to_lowercase() == key)
            || self
                .proxy_addresses
                .iter()
                .flatten()
                .filter_map(|proxy| proxy.split_once(':'))
                .any(|(kind, email)| {
                    kind.eq_ignore_ascii_case("smtp") && email.to_lowercase() == key
                })
        {
            return true;
        }

        let Some(upn) = &self.user.user_principal_name else {
            return false;
        };
        let upn = upn.comparison_key();
        // The invited domain is a DNS name, so the last underscore encodes @.
        // Compare both parts rather than treating a text prefix as identity.
        upn == key
            || upn
                .split_once("#ext#@")
                .and_then(|(invited_address, _)| invited_address.rsplit_once('_'))
                .is_some_and(|parts| key.split_once('@') == Some(parts))
    }
}

#[cfg(test)]
mod tests {
    use super::EntraUserAddressCandidate;
    use eyre::Result;

    #[test]
    fn matches_directory_aliases_and_the_invited_address() -> Result<()> {
        let candidate = facet_json::from_str::<EntraUserAddressCandidate>(
            r##"{
                "id": "aa000000-0000-0000-0000-000000000001",
                "displayName": "A guest account",
                "mail": "current@elsewhere.example",
                "otherMails": ["alternate@elsewhere.example"],
                "proxyAddresses": ["smtp:proxy@elsewhere.example", "SIP:sip@elsewhere.example"],
                "userPrincipalName": "first_last_home.example#EXT#@target.onmicrosoft.com"
            }"##,
        )?;
        for address in [
            "first_last@HOME.example",
            "first_last_home.example#ext#@target.onmicrosoft.com",
            "current@elsewhere.example",
            "alternate@Elsewhere.example",
            "PROXY@elsewhere.example",
        ] {
            assert!(candidate.matches_address(&address.parse()?), "{address}");
        }
        for address in [
            "first_last@home.example.org",
            "first@last_home.example",
            "last@home.example",
            "sip@elsewhere.example",
            "guest@target.onmicrosoft.com",
        ] {
            assert!(!candidate.matches_address(&address.parse()?), "{address}");
        }
        Ok(())
    }
}
