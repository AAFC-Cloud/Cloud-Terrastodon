use arbitrary::Arbitrary;
use arbitrary::Unstructured;
use eyre::Result;
use eyre::ensure;
use facet::Facet;
use std::fmt;
use std::str::FromStr;

/// A repository branch understood by the [Azure DevOps Git Items API](https://learn.microsoft.com/en-us/rest/api/azure/devops/git/items/get?view=azure-devops-rest-7.1).
/// Accepts a short branch name or a `refs/heads/` reference and stores the short branch name.
/// Names follow [Git reference formatting](https://git-scm.com/docs/git-check-ref-format).
#[derive(Debug, Clone, Eq, PartialEq, Ord, PartialOrd, Hash, Facet)]
#[facet(proxy = String)]
pub struct AzureDevOpsGitBranchName(String);

impl AzureDevOpsGitBranchName {
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl FromStr for AzureDevOpsGitBranchName {
    type Err = eyre::Report;

    fn from_str(input: &str) -> Result<Self> {
        let branch = input.strip_prefix("refs/heads/").unwrap_or(input);
        ensure!(
            !branch.is_empty()
                && !branch.contains("..")
                && !branch.contains("@{")
                && !branch.ends_with('.')
                && !branch
                    .chars()
                    .any(|c| c.is_ascii_control() || " ~^:?*[\\".contains(c))
                && branch.split('/').all(|part| {
                    !part.is_empty() && !part.starts_with('.') && !part.ends_with(".lock")
                }),
            "Invalid Git branch name {input:?}"
        );
        Ok(Self(branch.to_owned()))
    }
}

impl TryFrom<String> for AzureDevOpsGitBranchName {
    type Error = eyre::Report;

    fn try_from(input: String) -> Result<Self> {
        input.parse()
    }
}

impl From<&AzureDevOpsGitBranchName> for String {
    fn from(value: &AzureDevOpsGitBranchName) -> Self {
        value.0.clone()
    }
}

impl fmt::Display for AzureDevOpsGitBranchName {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

impl<'a> Arbitrary<'a> for AzureDevOpsGitBranchName {
    fn arbitrary(input: &mut Unstructured<'a>) -> arbitrary::Result<Self> {
        Ok(Self(format!("synthetic-{}", u32::arbitrary(input)?)))
    }
}

cloud_terrastodon_registry::register_thing!(AzureDevOpsGitBranchName);
cloud_terrastodon_registry::register_arbitrary!(AzureDevOpsGitBranchName);
