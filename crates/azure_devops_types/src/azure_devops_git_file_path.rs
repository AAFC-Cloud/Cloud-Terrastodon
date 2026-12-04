use arbitrary::Arbitrary;
use arbitrary::Unstructured;
use eyre::Result;
use eyre::ensure;
use facet::Facet;
use std::fmt;
use std::str::FromStr;

/// A file path relative to an Azure Repos Git repository root.
/// See the [Git Items Get 7.1 path parameter](https://learn.microsoft.com/en-us/rest/api/azure/devops/git/items/get?view=azure-devops-rest-7.1#uri-parameters).
/// A missing leading slash is normalized. The path retains its case and Unicode.
#[derive(Debug, Clone, Eq, PartialEq, Hash, Facet)]
#[facet(proxy = String)]
pub struct AzureDevOpsGitFilePath(String);

impl AzureDevOpsGitFilePath {
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl FromStr for AzureDevOpsGitFilePath {
    type Err = eyre::Report;

    fn from_str(input: &str) -> Result<Self> {
        let path = input.strip_prefix('/').unwrap_or(input);
        ensure!(
            path.split('/').all(|component| {
                !component.is_empty() && component != "." && component != ".."
            }) && !path.contains('\0'),
            "Expected a Git file path, got {input:?}"
        );
        Ok(Self(format!("/{path}")))
    }
}

impl TryFrom<String> for AzureDevOpsGitFilePath {
    type Error = eyre::Report;

    fn try_from(input: String) -> Result<Self> {
        input.parse()
    }
}

impl From<&AzureDevOpsGitFilePath> for String {
    fn from(value: &AzureDevOpsGitFilePath) -> Self {
        value.0.clone()
    }
}

impl fmt::Display for AzureDevOpsGitFilePath {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

impl<'a> Arbitrary<'a> for AzureDevOpsGitFilePath {
    fn arbitrary(input: &mut Unstructured<'a>) -> arbitrary::Result<Self> {
        Ok(Self(format!("/synthetic-{}.txt", u32::arbitrary(input)?)))
    }
}

cloud_terrastodon_registry::register_thing!(AzureDevOpsGitFilePath);
cloud_terrastodon_registry::register_arbitrary!(AzureDevOpsGitFilePath);
