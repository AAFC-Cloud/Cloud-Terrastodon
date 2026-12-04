use arbitrary::Arbitrary;
use facet::Facet;
use std::fmt;
use std::num::ParseIntError;
use std::str::FromStr;

/// Identifies a build log within a run.
/// [Azure DevOps Build Log API 7.1](https://learn.microsoft.com/en-us/rest/api/azure/devops/build/builds/get-build-log?view=azure-devops-rest-7.1)
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Arbitrary, Facet)]
#[facet(transparent)]
pub struct AzureDevOpsBuildLogId(i32);

impl AzureDevOpsBuildLogId {
    pub const fn new(value: i32) -> Self {
        Self(value)
    }

    pub const fn get(self) -> i32 {
        self.0
    }
}

impl FromStr for AzureDevOpsBuildLogId {
    type Err = ParseIntError;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        value.parse().map(Self)
    }
}

impl fmt::Display for AzureDevOpsBuildLogId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.fmt(f)
    }
}

cloud_terrastodon_registry::register_thing!(AzureDevOpsBuildLogId);
cloud_terrastodon_registry::register_arbitrary!(AzureDevOpsBuildLogId);
