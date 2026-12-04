use facet::Facet;
use jiff::Timestamp;

/// Azure DevOps can return the unset .NET DateTime on a timeline record.
#[derive(Facet)]
#[facet(transparent)]
pub(crate) struct AzureDevOpsBuildTimelineLastModifiedProxy(Option<String>);

impl TryFrom<AzureDevOpsBuildTimelineLastModifiedProxy> for Option<Timestamp> {
    type Error = jiff::Error;

    fn try_from(value: AzureDevOpsBuildTimelineLastModifiedProxy) -> Result<Self, Self::Error> {
        match value.0.as_deref() {
            None | Some("0001-01-01T00:00:00") => Ok(None),
            Some(timestamp) => timestamp.parse().map(Some),
        }
    }
}

impl From<&Option<Timestamp>> for AzureDevOpsBuildTimelineLastModifiedProxy {
    fn from(value: &Option<Timestamp>) -> Self {
        Self(value.as_ref().map(ToString::to_string))
    }
}
