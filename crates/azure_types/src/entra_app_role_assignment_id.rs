use arbitrary::Arbitrary;
use facet::Facet;
use std::str::FromStr;
use uuid::Uuid;

/// Opaque Microsoft Graph [appRoleAssignment ID](https://learn.microsoft.com/graph/api/resources/approleassignment?view=graph-rest-1.0#properties).
///
/// The SDK requires a nonblank URL segment with no leading or trailing
/// whitespace, path/query/fragment delimiters, or control characters that
/// cannot resolve to a parent or current directory. Graph does not prescribe a
/// UUID format for these IDs.
#[derive(Debug, Clone, Eq, PartialEq, Hash, Arbitrary, Facet)]
#[facet(proxy = String)]
pub struct EntraAppRoleAssignmentId(
    #[arbitrary(with = |u: &mut arbitrary::Unstructured<'_>| Ok(Uuid::arbitrary(u)?.simple().to_string()))]
     String,
);

impl EntraAppRoleAssignmentId {
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl FromStr for EntraAppRoleAssignmentId {
    type Err = eyre::Report;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        eyre::ensure!(
            !value.trim().is_empty()
                && value.trim() == value
                && !matches!(value, "." | "..")
                && !value.chars().any(char::is_control)
                && !value.contains(['/', '\\', '?', '#']),
            "Expected a nonblank app role assignment ID without surrounding whitespace, control characters, or URL path delimiters"
        );
        Ok(Self(value.to_owned()))
    }
}

crate::impl_facet_string_proxy!(EntraAppRoleAssignmentId, value => value.0.clone());

cloud_terrastodon_registry::register_thing!(EntraAppRoleAssignmentId);
cloud_terrastodon_registry::register_arbitrary!(EntraAppRoleAssignmentId);

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn assignment_ids_preserve_opaque_values_and_reject_ambiguous_segments() {
        for invalid in [
            "", "  ", " abc", "abc ", ".", "..", "abc\n", "a/b", "a\\b", "a?b", "a#b",
        ] {
            assert!(invalid.parse::<EntraAppRoleAssignmentId>().is_err());
        }
        let opaque = "Aa-_91+Z=";
        assert_eq!(
            opaque.parse::<EntraAppRoleAssignmentId>().unwrap().as_str(),
            opaque
        );
    }
}
