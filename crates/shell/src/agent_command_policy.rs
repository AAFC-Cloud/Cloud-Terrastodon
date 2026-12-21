use crate::AgentApprovalStore;
use crate::CommandProfileId;
use crate::CommandProfilePolicy;
use cloud_terrastodon_execution::ExecutionFuture;
use cloud_terrastodon_execution::OperationAuthorizationDecision;
use cloud_terrastodon_execution::OperationAuthorizationDecisionLog;
use cloud_terrastodon_execution::OperationAuthorizationDecisionRequest;
use cloud_terrastodon_execution::OperationAuthorizationPolicy;
use eyre::Result;
use std::sync::Arc;
use std::time::SystemTime;
use tokio::sync::Mutex;

type Revision = (u64, Option<(SystemTime, u64)>);

/// A running job's selected profile and decision log, always evaluated against
/// the rules of the same store that receives newly saved denials.
pub struct AgentCommandPolicy {
    store: AgentApprovalStore,
    profile: CommandProfileId,
    log: OperationAuthorizationDecisionLog,
    // Publish the parsed rules together with the revision they came from.
    snapshot: Mutex<Option<(Revision, Arc<CommandProfilePolicy>)>>,
}

impl AgentCommandPolicy {
    pub fn new(
        profile: CommandProfileId,
        store: AgentApprovalStore,
        log: OperationAuthorizationDecisionLog,
    ) -> Self {
        Self {
            profile,
            store,
            log,
            snapshot: Mutex::new(None),
        }
    }

    pub fn store(&self) -> &AgentApprovalStore {
        &self.store
    }
    pub fn profile(&self) -> &CommandProfileId {
        &self.profile
    }

    async fn current(&self) -> Result<Arc<CommandProfilePolicy>> {
        let mut cached = self.snapshot.lock().await;
        loop {
            let version = self.store.revision().await?;
            if let Some((loaded, policy)) = cached.as_ref()
                && *loaded == version
            {
                return Ok(policy.clone());
            }
            let store = self.store.clone();
            let rules = tokio::task::spawn_blocking(move || store.load()).await??;
            let next = Arc::new(
                CommandProfilePolicy::for_agent(&self.profile, &rules, self.log.clone())?
                    .with_history(self.store.history()),
            );
            if self.store.revision().await? == version {
                *cached = Some((version, next.clone()));
                return Ok(next);
            }
        }
    }
}

impl OperationAuthorizationPolicy for AgentCommandPolicy {
    fn enforces_agent_profile(&self) -> bool {
        // Failure to load, or an invalid mandatory baseline, fails closed.
        true
    }

    fn preview<'a>(
        &'a self,
        request: &'a OperationAuthorizationDecisionRequest,
    ) -> ExecutionFuture<'a, OperationAuthorizationDecision> {
        Box::pin(async move { self.current().await?.preview(request).await })
    }

    fn inspect<'a>(
        &'a self,
        request: &'a OperationAuthorizationDecisionRequest,
    ) -> ExecutionFuture<'a, OperationAuthorizationDecision> {
        Box::pin(async move { self.current().await?.inspect(request).await })
    }

    fn evaluate<'a>(
        &'a self,
        request: &'a OperationAuthorizationDecisionRequest,
    ) -> ExecutionFuture<'a, OperationAuthorizationDecision> {
        Box::pin(async move { self.current().await?.evaluate(request).await })
    }
}
