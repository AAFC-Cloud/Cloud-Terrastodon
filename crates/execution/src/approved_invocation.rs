use crate::InvocationPlan;
use std::sync::Arc;

/// A host's reviewed root or the plan governing an admitted operation's children.
#[derive(Clone)]
pub(crate) enum ApprovedInvocation {
    HostRoot(Arc<InvocationPlan>),
    Admitted(Arc<InvocationPlan>),
}

impl ApprovedInvocation {
    pub(crate) fn plan(&self) -> &InvocationPlan {
        match self {
            Self::HostRoot(plan) | Self::Admitted(plan) => plan,
        }
    }
}
