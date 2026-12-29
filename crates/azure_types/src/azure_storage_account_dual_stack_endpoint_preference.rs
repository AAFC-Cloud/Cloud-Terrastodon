use arbitrary::Arbitrary;
use facet::Facet;

/// Storage account endpoint publication preferences. Resource Graph may include additional IPv4 and default endpoint flags.
///
/// [Storage Resource Provider 2025-06-01 schema](https://learn.microsoft.com/en-us/rest/api/storagerp/storage-accounts/get-properties?view=rest-storagerp-2025-06-01#dualstackendpointpreference).
#[derive(Debug, PartialEq, Eq, Arbitrary, Facet)]
#[facet(rename_all = "camelCase")]
#[cfg_attr(debug_assertions, facet(deny_unknown_fields))]
pub struct AzureStorageAccountDualStackEndpointPreference {
    pub default_dual_stack_endpoints: Option<bool>,
    pub publish_ipv4_endpoint: Option<bool>,
    pub publish_ipv6_endpoint: Option<bool>,
}

cloud_terrastodon_registry::register_thing!(AzureStorageAccountDualStackEndpointPreference);
cloud_terrastodon_registry::register_arbitrary!(AzureStorageAccountDualStackEndpointPreference);

#[cfg(test)]
mod tests {
    use crate::AzureStorageAccountProperties;
    #[test]
    fn resource_graph_dual_stack_preferences() -> eyre::Result<()> {
        let properties: AzureStorageAccountProperties = facet_json::from_str(
            r#"{"dualStackEndpointPreference":{"defaultDualStackEndpoints":false,"publishIpv6Endpoint":false,"publishIpv4Endpoint":false}}"#,
        )?;
        let pref = properties.dual_stack_endpoint_preference.unwrap();
        assert_eq!(
            (
                pref.default_dual_stack_endpoints,
                pref.publish_ipv6_endpoint,
                pref.publish_ipv4_endpoint
            ),
            (Some(false), Some(false), Some(false))
        );
        let legacy: AzureStorageAccountProperties = facet_json::from_str(
            r#"{"dualStackEndpointPreference":{"publishIpv6Endpoint":true}}"#,
        )?;
        let pref = legacy.dual_stack_endpoint_preference.unwrap();
        assert_eq!(
            (
                pref.default_dual_stack_endpoints,
                pref.publish_ipv6_endpoint,
                pref.publish_ipv4_endpoint
            ),
            (None, Some(true), None)
        );
        Ok(())
    }
}
