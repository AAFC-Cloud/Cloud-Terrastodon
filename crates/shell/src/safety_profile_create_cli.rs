use crate::AgentApprovalStore;
use crate::AgentProfileSummary;
use crate::CommandProfileId;
use cloud_terrastodon_app::CliOutput;
use eyre::Result;
use facet::Facet;
use facet::Shape;
use teamy_cancellation::CancellationScope;

/// Create a rule profile with the mandatory baseline or fork a named profile.
#[derive(Debug, Facet)]
pub struct SafetyProfileCreateArgs {
    /// New profile ID.
    #[facet(figue::positional)]
    pub id: CommandProfileId,
    /// Fork this profile, preserving its reviewed and pending revisions.
    #[facet(figue::named)]
    pub from: Option<CommandProfileId>,
}

impl SafetyProfileCreateArgs {
    pub(crate) fn invoke(
        self,
        store: &AgentApprovalStore,
        scope: &CancellationScope,
    ) -> Result<CliOutput> {
        let policy = scope.with_deferral("creating a rule profile", |_| {
            store.create_profile(self.id.clone(), self.from.as_ref())
        })?;
        Ok(CliOutput::facet(AgentProfileSummary::from_policy(
            &policy, &self.id,
        )?))
    }
    pub(crate) fn static_source_shape(&self) -> &'static Shape {
        <AgentProfileSummary>::SHAPE
    }
}

cloud_terrastodon_registry::register_thing!(SafetyProfileCreateArgs);
