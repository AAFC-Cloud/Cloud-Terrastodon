use crate::AuthenticationProvider;
use crate::CallerPrincipal;
use crate::CanonicalizedOperationArguments;
use crate::CollectionProgress;
use crate::ExecutableRequest;
use crate::ExecutionEvent;
use crate::ExecutionFuture;
use crate::ExecutionOrigin;
use crate::InvocationDenied;
use crate::InvocationPlan;
use crate::LiveHandleRegistry;
use crate::OperationAuthentication;
use crate::OperationAuthorizationAskDetails;
use crate::OperationAuthorizationDecision;
use crate::OperationAuthorizationDecisionRequest;
use crate::OperationAuthorizationPermitDetails;
use crate::OperationAuthorizationPolicy;
use crate::OperationAuthorizationScopeContext;
use crate::OperationAuthorizationStalePermit;
use crate::ReadOnlyAuthorizationPolicy;
use crate::RequestExecution;
use crate::approved_invocation::ApprovedInvocation;
use crate::execution_mode::ExecutionMode;
use crate::scoped_join;
use cloud_terrastodon_auth_types::AuthSource;
use cloud_terrastodon_auth_types::AuthenticationSelection;
use cloud_terrastodon_auth_types::Authorization;
use cloud_terrastodon_auth_types::AzureBearerAuthenticationSelection;
use cloud_terrastodon_auth_types::AzureCredentialResource;
use cloud_terrastodon_auth_types::AzureDevOpsAuthSelection;
use cloud_terrastodon_auth_types::CloudTerrastodonAccountArgument;
use cloud_terrastodon_auth_types::CloudTerrastodonAccountId;
use cloud_terrastodon_auth_types::CloudTerrastodonAccountNamespace;
use cloud_terrastodon_auth_types::CloudTerrastodonAccountProfile;
use cloud_terrastodon_auth_types::CloudTerrastodonAccountScope;
use cloud_terrastodon_auth_types::CloudTerrastodonAccountService;
use cloud_terrastodon_auth_types::CloudTerrastodonCredentialSource;
use cloud_terrastodon_auth_types::ContainerRegistryBearerChallenge;
use cloud_terrastodon_azure_devops_types::AzureDevOpsOrganizationUrl;
use cloud_terrastodon_azure_types::AzureTenantAlias;
use cloud_terrastodon_azure_types::AzureTenantId;
use cloud_terrastodon_bmc_helix_types::BmcHelixServerId;
use cloud_terrastodon_cache::ArtifactEntry;
use cloud_terrastodon_cache::ArtifactRetention;
use cloud_terrastodon_cache::AuthPartition;
use cloud_terrastodon_cache::CacheEntryIdentity;
use cloud_terrastodon_cache::CacheKey;
use cloud_terrastodon_cache::CacheOperationOwner;
use cloud_terrastodon_cache::ExecutorKind;
use cloud_terrastodon_cache::NonEmptyString;
use cloud_terrastodon_cache::WorkAttempt;
use cloud_terrastodon_cache::WorkCache;
use cloud_terrastodon_cache::WorkOutput;
use cloud_terrastodon_cache::WorkReuse;
use eyre::Result;
use eyre::ensure;
use jiff::Timestamp;
use std::future::Future;
use std::future::IntoFuture;
use std::panic::Location;
use std::sync::Arc;
use std::sync::OnceLock;
use std::time::Duration;
use teamy_cancellation::CancellationError;
use teamy_cancellation::CancellationScope;
use teamy_cancellation::CancellationToken;
use tokio::sync::mpsc::UnboundedSender;
use tracing::Instrument;
use tracing::warn;
use url::Url;

/// Shared execution resources bound to an already-owned invocation lifetime.
///
/// Construction performs no discovery or I/O and creates no cancellation root.
/// Clones share the cache and provider; child callbacks retain dependency lineage
/// while receiving their own linked scope. A clone cannot extend its scope's life.
///
/// Pass this context to operations that need those execution resources. Helpers
/// that only need cancellation receive [`CancellationScope`] directly. The child
/// callbacks below rebind executor state for nested requests; they are not a
/// replacement for using cancellation scopes in local work.
#[derive(Clone)]
pub struct CloudTerrastodonExecutor {
    // Private fields preserve scope ownership, execution restrictions, and cache
    // ancestry when rebinding children.
    cache: WorkCache,
    authentication: Arc<dyn AuthenticationProvider>,
    account_scope: Option<Arc<CloudTerrastodonAccountScope>>,
    cancellation: CancellationScope,
    mode: ExecutionMode,
    caller: CallerPrincipal,
    live_handles: Arc<LiveHandleRegistry>,
    explicit_caller: bool,
    origin: ExecutionOrigin,
    scope_context: OperationAuthorizationScopeContext,
    stage_request: Option<Arc<OperationAuthorizationDecisionRequest>>,
    approved_invocation: Option<ApprovedInvocation>,
    active_permits: Vec<Arc<OperationAuthorizationPermitDetails>>,
    authorization_policies: Vec<Arc<dyn OperationAuthorizationPolicy>>,
    observer: Option<UnboundedSender<ExecutionEvent>>,
}

impl CloudTerrastodonExecutor {
    /// Stop new account work and drain required completion before deleting its
    /// credentials. The owner must perform credential removal after this returns.
    pub async fn retire_account(
        &self,
        account_id: CloudTerrastodonAccountId,
        source: Option<CloudTerrastodonCredentialSource>,
    ) -> Result<()> {
        ensure!(
            matches!(self.mode, ExecutionMode::Normal(_)),
            "credential infrastructure cannot retire accounts"
        );
        if let Some(scope) = self.account_scope() {
            scope.validate_argument(&CloudTerrastodonAccountArgument::Id(account_id))?;
        }
        let result = self
            .authentication
            .retire_account(account_id, source, &self.cache, &self.cancellation)
            .await;
        self.scoped_provider_result(result)
    }

    /// Stop new work for one Helix server and drain its admitted requests.
    pub async fn retire_bmc_helix_session(
        &self,
        account_id: CloudTerrastodonAccountId,
        server_id: BmcHelixServerId,
    ) -> Result<()> {
        ensure!(
            matches!(self.mode, ExecutionMode::Normal(_)),
            "credential infrastructure cannot retire Helix sessions"
        );
        if let Some(scope) = self.account_scope() {
            scope.validate_selection(AuthenticationSelection::BmcHelix {
                account_id,
                server_id,
            })?;
        }
        let result = self
            .authentication
            .retire_bmc_helix_session(account_id, server_id, &self.cache, &self.cancellation)
            .await;
        self.scoped_provider_result(result)
    }

    /// Resolve explicit CLI account metadata without selecting a current account
    /// or acquiring credentials. Concrete SDK requests never call this method.
    pub fn resolve_azure_authentication(
        &self,
        tenant_id: AzureTenantId,
        account: Option<&str>,
        source: AuthSource,
    ) -> Result<AzureBearerAuthenticationSelection> {
        ensure!(
            matches!(self.mode, ExecutionMode::Normal(_)),
            "credential infrastructure cannot resolve account selectors"
        );
        if let Some(scope) = self.account_scope() {
            ensure!(
                scope.tenant_id() == Some(tenant_id),
                "tenant is unavailable in demo mode"
            );
        }
        let scoped_account = self.scoped_account_selector(account)?;
        let result = self.authentication.resolve_azure_authentication(
            tenant_id,
            scoped_account.as_deref().or(account),
            source,
        );
        let selection = self.scoped_provider_result(result)?;
        self.validate_scoped_selection(selection.into())?;
        Ok(selection)
    }

    /// Resolve a named Entra account and infer the tenant from its registration.
    pub fn resolve_azure_account_authentication(
        &self,
        account: &CloudTerrastodonAccountArgument,
        source: AuthSource,
    ) -> Result<AzureBearerAuthenticationSelection> {
        ensure!(
            matches!(self.mode, ExecutionMode::Normal(_)),
            "credential infrastructure cannot resolve account selectors"
        );
        if let Some(scope) = self.account_scope() {
            scope.validate_argument(account)?;
            let tenant_id = scope
                .tenant_id()
                .ok_or_else(|| eyre::eyre!("tenant is unavailable in demo mode"))?;
            return self.resolve_azure_authentication(tenant_id, None, source);
        }
        self.authentication
            .resolve_azure_account_authentication(account, source)
    }

    /// Resolve a bearer account in an Entra tenant or a PAT account in the
    /// requested organization. A named bearer account can supply the tenant.
    pub fn resolve_azure_devops_authentication(
        &self,
        organization: &AzureDevOpsOrganizationUrl,
        tenant_id: Option<AzureTenantId>,
        account: Option<&str>,
        source: AuthSource,
    ) -> Result<AzureDevOpsAuthSelection> {
        ensure!(
            matches!(self.mode, ExecutionMode::Normal(_)),
            "credential infrastructure cannot resolve account selectors"
        );
        let tenant_id = match self
            .account_scope()
            .map(CloudTerrastodonAccountScope::namespace)
        {
            Some(CloudTerrastodonAccountNamespace::Entra {
                tenant_id: scoped_tenant,
            }) => {
                ensure!(
                    tenant_id.is_none_or(|requested| requested == *scoped_tenant),
                    "tenant is unavailable in demo mode"
                );
                Some(*scoped_tenant)
            }
            Some(CloudTerrastodonAccountNamespace::AzureDevOps {
                organization: scoped_organization,
            }) if scoped_organization == organization && tenant_id.is_none() => None,
            Some(_) => {
                eyre::bail!("organization or tenant is unavailable in demo mode");
            }
            None => tenant_id,
        };
        let scoped_account = self.scoped_account_selector(account)?;
        let result = self.authentication.resolve_azure_devops_authentication(
            organization,
            tenant_id,
            scoped_account.as_deref().or(account),
            source,
        );
        let selection = self.scoped_provider_result(result)?;
        self.validate_scoped_selection(selection.into())?;
        Ok(selection)
    }

    /// Resolve a Gitea account without reading its captured credential session.
    pub fn resolve_gitea_authentication(
        &self,
        instance: &str,
        account: Option<&str>,
    ) -> Result<CloudTerrastodonAccountId> {
        ensure!(
            matches!(self.mode, ExecutionMode::Normal(_)),
            "credential infrastructure cannot resolve account selectors"
        );
        if let Some(scope) = self.account_scope() {
            ensure!(
                matches!(
                    scope.namespace(),
                    CloudTerrastodonAccountNamespace::Gitea { instance: scoped }
                        if instance.parse::<CloudTerrastodonAccountService>().is_ok_and(|requested| *scoped == requested)
                ),
                "service instance is unavailable in demo mode"
            );
        }
        let scoped_account = self.scoped_account_selector(account)?;
        let result = self
            .authentication
            .resolve_gitea_authentication(instance, scoped_account.as_deref().or(account));
        let account_id = self.scoped_provider_result(result)?;
        self.validate_scoped_selection(AuthenticationSelection::Gitea { account_id })?;
        Ok(account_id)
    }

    /// Inspect non-secret local account metadata without reading credentials or making network calls.
    /// Demo mode restricts visibility to the scoped account alone.
    pub fn lookup_account_metadata(
        &self,
        selector: &CloudTerrastodonAccountArgument,
    ) -> Result<Option<CloudTerrastodonAccountProfile>> {
        if let Some(scope) = self.account_scope() {
            if scope.validate_argument(selector).is_err() {
                return Ok(None);
            }
            let scoped = CloudTerrastodonAccountArgument::Id(scope.account_id());
            let profile =
                self.scoped_provider_result(self.authentication.lookup_account_metadata(&scoped))?;
            return Ok(profile.filter(|entry| entry.id == scope.account_id()));
        }
        self.authentication.lookup_account_metadata(selector)
    }

    /// Resolve a local Azure tenant alias to its GUID using provider-supplied local metadata.
    /// Demo mode restricts matches to the scoped tenant.
    pub fn resolve_local_tenant_alias(
        &self,
        alias: &AzureTenantAlias,
    ) -> Result<Option<AzureTenantId>> {
        let resolved = self.authentication.resolve_local_tenant_alias(alias)?;
        if let Some(scope) = self.account_scope() {
            return Ok(resolved.filter(|tenant_id| scope.tenant_id() == Some(*tenant_id)));
        }
        Ok(resolved)
    }

    /// List local aliases for an Azure tenant GUID using provider-supplied local metadata.
    /// Demo mode restricts visibility to the scoped tenant.
    pub fn lookup_local_tenant_aliases(
        &self,
        tenant_id: AzureTenantId,
    ) -> Result<Vec<AzureTenantAlias>> {
        if let Some(scope) = self.account_scope()
            && scope.tenant_id() != Some(tenant_id)
        {
            return Ok(Vec::new());
        }
        self.authentication.lookup_local_tenant_aliases(tenant_id)
    }

    /// Pass only the scoped account ID to the provider, including for an omitted
    /// selector. This avoids discovery through configured defaults or alias collisions.
    fn scoped_account_selector(&self, account: Option<&str>) -> Result<Option<String>> {
        let Some(scope) = self.account_scope() else {
            return Ok(None);
        };
        if let Some(account) = account {
            scope.validate_argument(&account.parse()?)?;
        }
        Ok(Some(scope.account_id().to_string()))
    }

    fn validate_scoped_selection(&self, selection: AuthenticationSelection) -> Result<()> {
        match self.account_scope() {
            Some(scope) => scope.validate_selection(selection),
            None => Ok(()),
        }
    }

    // Providers may report global catalogue errors while loading the selected
    // profile or its credentials. Those details are private in a scoped window.
    fn scoped_provider_result<T>(&self, result: Result<T>) -> Result<T> {
        match result {
            Err(error) if self.account_scope.is_some() && !error.is::<CancellationError>() => {
                eyre::bail!("could not authenticate the selected demo account");
            }
            result => result,
        }
    }

    /// Resolve a captured tea profile only for its configured service instance.
    pub fn gitea_session(
        &self,
        account_id: CloudTerrastodonAccountId,
        instance: &str,
    ) -> Result<Arc<crate::GiteaCommandSession>> {
        self.admit(&AuthenticationSelection::Gitea { account_id })?;
        self.scoped_provider_result(self.authentication.gitea_session(account_id, instance))
    }
    /// Bind explicitly supplied resources to an existing bounded scope.
    pub fn new(
        cache: WorkCache,
        authentication: Arc<dyn AuthenticationProvider>,
        cancellation: CancellationScope,
    ) -> Self {
        Self {
            cache,
            authentication,
            account_scope: None,
            cancellation,
            mode: ExecutionMode::Normal(None),
            caller: CallerPrincipal::Human,
            live_handles: Arc::default(),
            explicit_caller: false,
            origin: ExecutionOrigin::User,
            scope_context: OperationAuthorizationScopeContext::default(),
            stage_request: None,
            approved_invocation: None,
            active_permits: Vec::new(),
            authorization_policies: Vec::new(),
            observer: None,
        }
    }

    /// Bind the command's origin at its dispatch boundary.
    pub fn with_origin(&self, origin: ExecutionOrigin) -> Self {
        if !self.caller.is_human() || self.explicit_caller && origin == self.origin {
            return self.clone();
        }
        Self {
            caller: CallerPrincipal::from_scope(origin, &self.scope_context),
            explicit_caller: false,
            origin,
            ..self.clone()
        }
    }

    pub fn live_handles(&self) -> &Arc<LiveHandleRegistry> {
        &self.live_handles
    }
    /// Host teardown requires the exact authenticated owner. A reader with
    /// the identifier alone cannot cancel another principal's producer.
    pub fn revoke_owned_handle(&self, id: crate::LiveHandleId) -> bool {
        self.caller != CallerPrincipal::AnonymousAgent
            && self
                .live_handles
                .lookup(id)
                .is_some_and(|d| d.owner == self.caller)
            && self.live_handles.revoke(id)
    }
    pub fn caller(&self) -> &CallerPrincipal {
        &self.caller
    }
    pub fn with_caller(mut self, caller: CallerPrincipal) -> Self {
        if !self.caller.is_human() && caller != self.caller {
            return self;
        }
        self.origin = caller.origin();
        self.caller = caller;
        self.explicit_caller = true;
        self
    }
    /// Identify who initiated the command, including from nested work.
    pub fn origin(&self) -> ExecutionOrigin {
        self.origin
    }

    /// Bind the hierarchical authorization scope context (`thread_id`, `turn_id`, `tool_call_id`).
    pub fn with_scope_context(
        &self,
        mut scope_context: OperationAuthorizationScopeContext,
    ) -> Self {
        if !self.caller.is_human() && scope_context.thread_id.as_deref() != self.caller.chat_id() {
            scope_context.thread_id = self.caller.chat_id().map(str::to_owned);
            scope_context.turn_id = None;
            scope_context.tool_call_id = None;
        }
        Self {
            caller: if self.explicit_caller || !self.caller.is_human() {
                self.caller.clone()
            } else {
                CallerPrincipal::from_scope(self.origin, &scope_context)
            },
            scope_context,
            ..self.clone()
        }
    }

    /// Inspect the active hierarchical authorization scope context.
    pub fn scope_context(&self) -> &OperationAuthorizationScopeContext {
        &self.scope_context
    }

    /// Append an async authorization policy layer to this executor and its descendants.
    ///
    /// Policy stacking is strictly monotonic: adding a layer can only narrow
    /// permissions (intersection of every active layer) and can never override
    /// a parent layer's denial or widen an existing restriction.
    pub fn with_authorization_policy(&self, policy: Arc<dyn OperationAuthorizationPolicy>) -> Self {
        let mut authorization_policies = self.authorization_policies.clone();
        authorization_policies.push(policy);
        Self {
            authorization_policies,
            ..self.clone()
        }
    }

    /// Attach a monotonic read-only subshell policy layer that denies any
    /// operation whose transitive action subspace contains non-read effects or
    /// lacks a declared subspace snapshot.
    pub fn with_read_only_policy(&self) -> Self {
        self.with_authorization_policy(Arc::new(ReadOnlyAuthorizationPolicy))
    }

    /// Inspect the active top-level permits currently governing nested child calls.
    pub fn active_permits(&self) -> &[Arc<OperationAuthorizationPermitDetails>] {
        &self.active_permits
    }

    /// Bound `factory` by an authorized execution timeout wired into a child
    /// `teamy-cancellation` scope so runaway executions abort cooperatively
    /// with a diagnostic identifying the operation and permit timeout.
    pub async fn with_execution_timeout<C, F, T, E>(
        &self,
        timeout: Duration,
        operation: String,
        factory: C,
    ) -> Result<T, E>
    where
        C: FnOnce(Self) -> F,
        F: IntoFuture<Output = Result<T, E>>,
        E: From<CancellationError>,
    {
        let (token, work) = self.cancellable_child_scope(factory);
        let timer_token = token.clone();
        let timer = tokio::spawn(async move {
            tokio::time::sleep(timeout).await;
            timer_token.request_cancel(format!(
                "operation `{operation}` exceeded authorized execution timeout of {timeout:?}"
            ));
        });
        let result = work.await;
        timer.abort();
        result
    }

    /// Bound `factory` by a stage-requested `--stop-after-duration` wired into a child
    /// `teamy-cancellation` scope, monotonically clamped by any tighter active host
    /// permit `execution_timeout` so a stage can shorten its deadline but never extend
    /// an authorized host cap.
    pub async fn with_stop_after_duration<C, F, T, E>(
        &self,
        requested: Duration,
        requested_label: &str,
        stage_command: &str,
        factory: C,
    ) -> Result<T, E>
    where
        C: FnOnce(Self) -> F,
        F: IntoFuture<Output = Result<T, E>>,
        E: From<CancellationError>,
    {
        let host_cap = self
            .active_permits
            .iter()
            .filter_map(|permit| permit.execution_timeout)
            .min();
        let (effective, reason) = match host_cap {
            Some(cap) if cap < requested => (
                cap,
                format!(
                    "stage `{stage_command}` exceeded authorized host permit execution timeout of {cap:?} (clamped from --stop-after-duration {requested_label})"
                ),
            ),
            _ => (
                requested,
                format!(
                    "stage `{stage_command}` cancelled after --stop-after-duration {requested_label}"
                ),
            ),
        };
        let (token, work) = self.cancellable_child_scope(factory);
        let timer_token = token.clone();
        let timer = tokio::spawn(async move {
            tokio::time::sleep(effective).await;
            timer_token.request_cancel(reason);
        });
        let result = work.await;
        timer.abort();
        result
    }

    /// Carry the parsed stage's input metadata into typed operation dispatch.
    pub fn with_stage_request(&self, request: OperationAuthorizationDecisionRequest) -> Self {
        Self {
            stage_request: Some(Arc::new(request)),
            ..self.clone()
        }
    }
    /// The shell stage about to dispatch. This is input to authorization, never a permit.
    pub fn stage_request(&self) -> Option<&OperationAuthorizationDecisionRequest> {
        self.stage_request.as_deref()
    }
    /// Inspect policy without consuming grants. An inner error describes a pending ask.
    pub async fn preview_authorization(
        &self,
        request: &OperationAuthorizationDecisionRequest,
        require_permit: bool,
    ) -> Result<Result<(), String>, InvocationDenied> {
        self.check_authorization_request(request, require_permit, |policy, request| {
            policy.preview(request)
        })
        .await
    }
    /// A disclosure needs a positive permit, even if all installed policies abstain.
    pub async fn admit_disclosure(
        &self,
        request: &OperationAuthorizationDecisionRequest,
    ) -> Result<(), InvocationDenied> {
        self.admit_explicit(request).await
    }
    /// Require a positive permit even if every policy abstains.
    pub async fn admit_explicit(
        &self,
        request: &OperationAuthorizationDecisionRequest,
    ) -> Result<(), InvocationDenied> {
        self.check_authorization_request(request, true, |policy, request| policy.evaluate(request))
            .await?
            .map_err(InvocationDenied::new)
    }
    /// Check the proposal before resolving identity selectors. Never spend a use.
    pub async fn inspect_authorization_request(
        &self,
        request: &OperationAuthorizationDecisionRequest,
    ) -> Result<(), InvocationDenied> {
        self.check_authorization_request(request, false, |policy, request| policy.inspect(request))
            .await?
            .map_err(InvocationDenied::new)
    }

    /// Admit a shell command that has no separate operation dispatch.
    pub async fn evaluate_authorization_request(
        &self,
        decision_request: &OperationAuthorizationDecisionRequest,
    ) -> Result<(), InvocationDenied> {
        self.check_authorization_request(decision_request, false, |policy, request| {
            policy.evaluate(request)
        })
        .await?
        .map_err(InvocationDenied::new)
    }

    async fn check_authorization_request(
        &self,
        decision_request: &OperationAuthorizationDecisionRequest,
        require_permit: bool,
        decide: for<'a> fn(
            &'a dyn OperationAuthorizationPolicy,
            &'a OperationAuthorizationDecisionRequest,
        ) -> ExecutionFuture<'a, OperationAuthorizationDecision>,
    ) -> Result<Result<(), String>, InvocationDenied> {
        self.check_leases(decision_request)?;
        let needs_command = decision_request.referenced_resources().next().is_some();
        let mut permitted = false;
        let mut grants = Vec::new();
        if self.authorization_policies.is_empty()
            && (!needs_command
                || (self.caller.is_human()
                    && decision_request.unowned_resources().next().is_none()))
        {
            return Ok(if require_permit {
                Err("Explicit authorization required".into())
            } else {
                Ok(())
            });
        }
        let now = Timestamp::now();
        let mut pending_asks: Vec<OperationAuthorizationAskDetails> = Vec::new();
        let mut ask_reason = None;
        let result =
            crate::operation_authorization_decision_log::admit_stack(decision_request, async {
                for policy in &self.authorization_policies {
                    let decision =
                        decide(policy.as_ref(), decision_request)
                            .await
                            .map_err(|error| {
                                InvocationDenied::new(format!(
                                    "Authorization policy evaluation failed for `{}`: {error:#}",
                                    decision_request.operation
                                ))
                            })?;
                    match decision {
                        OperationAuthorizationDecision::Abstain => {}
                        OperationAuthorizationDecision::Deny(deny) => {
                            return Err(InvocationDenied::new(deny.format_diagnostic()));
                        }
                        OperationAuthorizationDecision::Ask(ask) => {
                            pending_asks.push(ask);
                        }
                        OperationAuthorizationDecision::Permit(permit) => {
                            permitted = true;
                            grants.extend(permit.resource_grants.iter().cloned());
                            if permit.is_expired_at(now).map_err(|error| {
                                InvocationDenied::new(format!(
                                    "Failed to verify permit expiration for `{}`: {error:#}",
                                    decision_request.operation
                                ))
                            })? {
                                return Err(InvocationDenied::new(format!(
                                    "Authorization permit `{}` for `{}` has expired",
                                    permit.permit_id, decision_request.operation
                                )));
                            }
                            if let Some(actual) = decision_request.subspace_snapshot.as_ref()
                                && let Err(drift) = permit.covers_snapshot(actual)
                            {
                                let stale = OperationAuthorizationStalePermit {
                                    permit_id: permit.permit_id,
                                    granted_at: permit.granted_at,
                                    drift_diagnostic: drift,
                                };
                                return Err(InvocationDenied::new(stale.format_notice()));
                            }
                        }
                    }
                }
                if let Some(OperationAuthorizationDecision::Ask(ask)) =
                    decision_request.resource_ask(&grants)
                {
                    pending_asks.push(ask);
                }
                if needs_command && !permitted && pending_asks.is_empty() {
                    return Err(InvocationDenied::new(format!(
                        "Authorization required for {}",
                        decision_request.operation
                    )));
                }
                self.check_leases(decision_request)?;
                ask_reason = pending_asks
                    .into_iter()
                    .next()
                    .map(|ask| ask.format_diagnostic(&decision_request.operation))
                    .or_else(|| {
                        (require_permit && !permitted)
                            .then(|| "Explicit authorization required".to_string())
                    });
                if let Some(reason) = &ask_reason {
                    return Err(InvocationDenied::new(reason.clone()));
                }
                Ok(())
            })
            .await;
        match ask_reason {
            Some(reason) => Ok(Err(reason)),
            None => result.map(Ok),
        }
    }

    /// Return whether any async authorization policy layers are attached to this executor.
    pub fn has_authorization_policies(&self) -> bool {
        !self.authorization_policies.is_empty()
    }

    pub fn has_agent_profile(&self) -> bool {
        self.authorization_policies
            .iter()
            .any(|policy| policy.enforces_agent_profile())
    }

    /// Bind an approved command plan at the dispatch boundary. Descendants
    /// receive the plan for their own call after executor admission.
    pub fn with_approved_invocation(&self, plan: InvocationPlan) -> Result<Self, InvocationDenied> {
        if self.approved_invocation.is_some() {
            return Err(InvocationDenied::new(
                "An active invocation plan cannot be replaced".to_owned(),
            ));
        }
        Ok(Self {
            approved_invocation: Some(ApprovedInvocation::HostRoot(Arc::new(plan))),
            ..self.clone()
        })
    }

    pub(crate) fn requires_invocation_admission(&self) -> bool {
        self.approved_invocation.is_some()
            || self.stage_request.is_some()
            || !self.active_permits.is_empty()
            || !self.authorization_policies.is_empty()
    }

    /// An external process boundary always needs a fresh affirmative decision.
    /// A host-approved plan or an inherited parent permit alone is insufficient.
    pub async fn admit_provider(
        &self,
        plan: InvocationPlan,
        input: String,
        arguments: crate::CanonicalOperationArguments,
    ) -> Result<(Self, Option<Duration>), InvocationDenied> {
        let operation = plan.operation().to_owned();
        let (admitted, timeout) = self
            .clone()
            .admit_invocation_with_metadata(
                operation.clone(),
                vec![input],
                Some(plan),
                Some(CanonicalizedOperationArguments {
                    canonical: arguments,
                    resources: Vec::new(),
                    presented: Default::default(),
                }),
                Some(&operation),
            )
            .await?;
        if admitted.active_permits.len() <= self.active_permits.len() {
            return Err(InvocationDenied::new(format!(
                "Explicit permit required for {operation}"
            )));
        }
        Ok((admitted, timeout))
    }

    fn check_leases(
        &self,
        decision_request: &OperationAuthorizationDecisionRequest,
    ) -> Result<(), InvocationDenied> {
        for resource in decision_request.referenced_resources() {
            let Some(id) = resource.live_handle_id else {
                continue;
            };
            let current = self
                .live_handles
                .lookup(id)
                .ok_or_else(|| InvocationDenied::new(format!("Live handle NotFound: {id}")))?;
            if current.revoked
                || current.generation != resource.generation
                || current.owner != resource.owner
                || current.kind != resource.kind
                || current.id != resource.id
                || !resource
                    .required_rights
                    .iter()
                    .all(|r| current.rights.contains(r))
            {
                return Err(InvocationDenied::new(format!(
                    "Invalid live handle lease or insufficient rights: {id}"
                )));
            }
        }
        if let Some(OperationAuthorizationDecision::Deny(d)) =
            decision_request.revoked_denial(Timestamp::now())
        {
            return Err(InvocationDenied::new(d.format_diagnostic()));
        }
        let needs_command = decision_request.referenced_resources().next().is_some();
        if needs_command
            && (decision_request.origin != self.origin
                || decision_request.effective_caller() != self.caller)
        {
            return Err(InvocationDenied::new(
                "Resource request caller does not match executor".to_owned(),
            ));
        }
        Ok(())
    }

    pub(crate) async fn admit_invocation_with_metadata(
        mut self,
        operation: String,
        argument_shapes: Vec<String>,
        plan: Option<InvocationPlan>,
        canonicalized: Option<CanonicalizedOperationArguments>,
        approved_root: Option<&str>,
    ) -> Result<(Self, Option<Duration>), InvocationDenied> {
        let snapshot = plan.as_ref().map(InvocationPlan::to_snapshot);

        // Enforce host-approved root / child plan bounds when attached.
        if let Some(root_operation) = approved_root {
            match &self.approved_invocation {
                None => {}
                Some(ApprovedInvocation::HostRoot(approved_plan))
                    if approved_plan.operation() == root_operation =>
                {
                    self.approved_invocation =
                        Some(ApprovedInvocation::Admitted(approved_plan.clone()));
                }
                Some(approved) => {
                    return Err(InvocationDenied::new(format!(
                        "Approved {} cannot enter root {root_operation}",
                        approved.plan().operation(),
                    )));
                }
            }
        } else if let Some(parent) = &self.approved_invocation {
            parent.plan().admit_child(&operation, plan.as_ref())?;
            self.approved_invocation = plan
                .as_ref()
                .map(|child_plan| ApprovedInvocation::Admitted(Arc::new(child_plan.clone())));
        }

        // Enforce every active parent permit's snapshotted transitive subspace tree
        // and narrow each parent permit to its matched approved child subtree so
        // grandchildren remain bounded by the original snapshot.
        let mut narrowed_parent_permits = Vec::with_capacity(self.active_permits.len());
        for parent_permit in &self.active_permits {
            let matched_child = parent_permit
                .approved_subspace_snapshot
                .resolve_admitted_child(&operation, snapshot.as_ref())
                .map_err(InvocationDenied::new)?;
            let mut narrowed = (**parent_permit).clone();
            narrowed.approved_subspace_snapshot = matched_child.clone();
            narrowed_parent_permits.push(Arc::new(narrowed));
        }

        let mut execution_timeout: Option<Duration> = None;
        let mut newly_granted_permits: Vec<Arc<OperationAuthorizationPermitDetails>> = Vec::new();

        if !self.authorization_policies.is_empty()
            || self.stage_request.is_some()
            || canonicalized
                .as_ref()
                .is_some_and(|a| !a.resources.is_empty())
        {
            let stage = self.stage_request.take();
            let mut scope_context = self.scope_context.clone();
            scope_context.attempt_id = stage.as_ref().and_then(|s| s.scope_context.attempt_id);
            let decision_request = OperationAuthorizationDecisionRequest {
                caller: Some(self.caller.clone()),
                argument_provenance: stage
                    .as_ref()
                    .map(|s| s.argument_provenance.clone())
                    .unwrap_or_default(),
                resources: stage
                    .iter()
                    .flat_map(|s| s.resources.iter())
                    .chain(canonicalized.iter().flat_map(|args| args.resources.iter()))
                    .cloned()
                    .collect(),
                pipeline_input: stage.and_then(|s| s.pipeline_input.clone()),
                operation: operation.clone(),
                argument_shapes,
                canonical_arguments: canonicalized.as_ref().map(|args| args.canonical.clone()),
                presented_arguments: canonicalized.as_ref().map(|args| args.presented.clone()),
                subspace_snapshot: snapshot.clone(),
                origin: self.origin,
                scope_context,
                parent_permit: self
                    .active_permits
                    .first()
                    .map(|permit| Box::new((**permit).clone())),
            };

            self.check_leases(&decision_request)?;
            if self.authorization_policies.is_empty()
                && !self.caller.is_human()
                && decision_request.referenced_resources().next().is_some()
            {
                return Err(InvocationDenied::new(
                    "Resource use requires authorization".to_owned(),
                ));
            }
            let now = Timestamp::now();
            let mut pending_asks: Vec<OperationAuthorizationAskDetails> = Vec::new();

            crate::operation_authorization_decision_log::admit_stack(&decision_request, async {
                for policy in &self.authorization_policies {
                    let decision = policy.evaluate(&decision_request).await.map_err(|error| {
                        InvocationDenied::new(format!(
                            "Authorization policy evaluation failed for `{operation}`: {error:#}"
                        ))
                    })?;
                    match decision {
                        OperationAuthorizationDecision::Abstain => {}
                        OperationAuthorizationDecision::Deny(deny) => {
                            return Err(InvocationDenied::new(deny.format_diagnostic()));
                        }
                        OperationAuthorizationDecision::Ask(ask) => {
                            pending_asks.push(ask);
                        }
                        OperationAuthorizationDecision::Permit(permit) => {
                            if !permit.matches_identity(&decision_request) {
                                return Err(InvocationDenied::new(format!(
                                    "Authorization permit does not match caller, operation or arguments for {operation}"
                                )));
                            }
                            if permit.is_expired_at(now).map_err(|error| {
                                InvocationDenied::new(format!(
                                    "Failed to verify permit expiration for `{operation}`: {error:#}"
                                ))
                            })? {
                                return Err(InvocationDenied::new(format!(
                                    "Authorization permit `{}` for `{operation}` has expired",
                                    permit.permit_id
                                )));
                            }
                            if let Some(actual) = snapshot.as_ref() {
                                if let Err(drift) = permit.covers_snapshot(actual) {
                                    let stale = OperationAuthorizationStalePermit {
                                        permit_id: permit.permit_id,
                                        granted_at: permit.granted_at,
                                        drift_diagnostic: drift,
                                    };
                                    return Err(InvocationDenied::new(stale.format_notice()));
                                }
                            } else if permit.operation != operation {
                                return Err(InvocationDenied::new(format!(
                                    "Authorization permit for `{}` cannot authorize `{operation}`",
                                    permit.operation
                                )));
                            }
                            if let Some(timeout) = permit.execution_timeout {
                                execution_timeout = Some(match execution_timeout {
                                    Some(current) => current.min(timeout),
                                    None => timeout,
                                });
                            }
                            newly_granted_permits.push(Arc::from(permit));
                        }
                    }
                }

                let grants: Vec<_> = newly_granted_permits.iter().flat_map(|p| p.resource_grants.iter().cloned()).collect();
                if let Some(OperationAuthorizationDecision::Ask(ask)) = decision_request.resource_ask(&grants) {
                    pending_asks.push(ask);
                }
                self.check_leases(&decision_request)?;
                if let Some(ask) = pending_asks.into_iter().next() {
                    return Err(InvocationDenied::new(ask.format_diagnostic(&operation)));
                }
                Ok(())
            })
            .await?;
        }

        narrowed_parent_permits.extend(newly_granted_permits);
        self.active_permits = narrowed_parent_permits;
        Ok((self, execution_timeout))
    }

    /// Restrict this invocation and its descendants to a single account.
    ///
    /// The window owner keeps an unscoped executor for leaving demo mode.
    pub fn with_account_scope(&self, scope: CloudTerrastodonAccountScope) -> Self {
        Self {
            account_scope: Some(Arc::new(scope)),
            ..self.clone()
        }
    }

    pub fn account_scope(&self) -> Option<&CloudTerrastodonAccountScope> {
        self.account_scope.as_deref()
    }

    /// Replace the injected provider for embedding or a retained execution lease.
    ///
    /// This is not account or source selection: ordinary callers put that
    /// selection on their request and use the existing shared provider. Request
    /// adapters must not replace an injected provider implicitly. The returned
    /// handle shares the cache, cancellation scope, and semantic dependency
    /// ancestry; the original handle keeps its provider. Credential infrastructure
    /// cannot replace its provider to escape authorization reentry restrictions.
    pub fn with_authentication(
        &self,
        authentication: Arc<dyn AuthenticationProvider>,
    ) -> Result<Self> {
        ensure!(
            matches!(self.mode, ExecutionMode::Normal(_)),
            "credential infrastructure cannot replace its authentication provider"
        );
        Ok(Self {
            authentication,
            ..self.clone()
        })
    }

    /// Bind an explicit cache owner before starting a top-level unit of work.
    ///
    /// The returned executor retains the provider, cancellation scope, and
    /// observer. Children of a cache initializer inherit its existing owner.
    pub fn with_work_cache(&self, cache: WorkCache) -> Result<Self> {
        ensure!(
            matches!(self.mode, ExecutionMode::Normal(None)),
            "a cache owner can only be replaced outside cached work and credential infrastructure"
        );
        Ok(Self {
            cache,
            ..self.clone()
        })
    }

    /// The bounded scope for checkpoints and lower transport operations.
    pub fn cancellation(&self) -> &CancellationScope {
        &self.cancellation
    }

    /// The explicit owner for invalidation and low-level artifact adapters.
    /// Semantic initialization uses [`Self::cached_work`] or
    /// [`Self::cached_work_with_artifacts`] to retain admission and dependency
    /// ancestry rather than calling the low cache directly.
    /// Credential infrastructure cannot access general execution artifacts.
    pub fn cache(&self) -> Result<&WorkCache> {
        ensure!(
            matches!(self.mode, ExecutionMode::Normal(_)),
            "credential infrastructure cannot access the general work cache"
        );
        Ok(&self.cache)
    }

    /// Bind a request without running it, capturing its caller's tracing context.
    #[track_caller]
    pub fn execute<'a, R>(&'a self, request: R) -> RequestExecution<'a, R>
    where
        R: ExecutableRequest + 'a,
        R::Output: 'a,
        R::Error: 'a,
    {
        RequestExecution {
            executor: self,
            request,
            invalidation: None,
            span: tracing::trace_span!(
                "execute_request",
                request = std::any::type_name::<R>(),
                file = Location::caller().file(),
                line = Location::caller().line(),
                column = Location::caller().column(),
            )
            .or_current(),
        }
    }

    pub(crate) fn with_observer(&self, observer: UnboundedSender<ExecutionEvent>) -> Self {
        Self {
            observer: Some(observer),
            ..self.clone()
        }
    }

    pub(crate) fn report_event(&self, event: ExecutionEvent) {
        if let Some(observer) = &self.observer {
            // A dropped observer is not an execution failure. The channel carries
            // notifications only and never controls the lifetime of the work.
            if let Err(e) = observer.send(event) {
                warn!("failed to report execution event: {e:#}");
            }
        }
    }

    /// Report progress belonging to this initializer, without retaining a callback
    /// in request data or a shared cache entry. Waiting callers do not inherit it.
    pub fn report_progress(&self, progress: CollectionProgress) {
        self.report_event(ExecutionEvent::Progress(progress));
    }

    /// Share an already decoded page with the initializer's observer.
    pub fn report_collection_page<T: Send + Sync + 'static>(&self, index: usize, page: &Arc<T>) {
        if self.observer.is_some() {
            self.report_event(ExecutionEvent::CollectionPage {
                index,
                payload: page.clone(),
            });
        }
    }

    /// Check owned authentication policy without acquiring credentials.
    pub fn admit(&self, selection: &AuthenticationSelection) -> Result<AuthPartition> {
        self.validate_scoped_selection(*selection)?;
        self.scoped_provider_result(self.authentication.admit(selection))
    }

    /// Check service-bound account scope before cache lookup or credential use.
    pub fn validate_authentication_target(
        &self,
        selection: &AuthenticationSelection,
        target: &Url,
    ) -> Result<()> {
        self.validate_scoped_selection(*selection)?;
        self.scoped_provider_result(self.authentication.validate_target(selection, target))
    }

    pub(crate) fn admit_operation_authentication(
        &self,
        authentication: OperationAuthentication,
    ) -> Result<Self> {
        self.validate_authentication_target(&authentication.selection, &authentication.target)?;
        self.with_authentication_lease(&authentication.selection)
    }

    /// Borrow the authorization for a validated Helix request from the admitted provider.
    pub fn bmc_helix_authorization(
        &self,
        selection: &AuthenticationSelection,
        target: &Url,
    ) -> Result<Authorization> {
        ensure!(
            matches!(self.mode, ExecutionMode::Normal(_)),
            "credential acquisition cannot recursively request authorization"
        );
        self.validate_authentication_target(selection, target)?;
        self.scoped_provider_result(
            self.authentication
                .bmc_helix_authorization(selection, target),
        )
    }

    /// Retain this request's admitted credential session through all completion
    /// work. New leases fail after retirement; existing leases keep the same
    /// identity so logout cannot interrupt post-mutation cache invalidation.
    pub fn with_authentication_lease(&self, selection: &AuthenticationSelection) -> Result<Self> {
        self.validate_scoped_selection(*selection)?;
        match self.scoped_provider_result(self.authentication.lease(selection))? {
            Some(provider) => self.with_authentication(provider),
            None => {
                self.admit(selection)?;
                Ok(self.clone())
            }
        }
    }

    /// Run admitted account work in its own cancellation signal. Retiring an
    /// account interrupts optional work without cancelling unrelated caller work;
    /// linked deferred units keep polling through their required completion.
    pub async fn with_account_cancellation<C, F, T, E>(&self, factory: C) -> Result<T, E>
    where
        C: FnOnce(Self) -> F,
        F: IntoFuture<Output = Result<T, E>>,
        E: From<CancellationError>,
    {
        let (token, work) = self.cancellable_child_scope(factory);
        let _listeners = self
            .authentication
            .retirement_tokens()
            .into_iter()
            .map(|retirement| {
                let token = token.clone();
                retirement.register_listener(move |reason| token.request_cancel(reason))
            })
            .collect::<Vec<_>>();
        work.await
    }

    /// Acquire credentials in a linked infrastructure scope, outside semantic work.
    #[track_caller]
    pub fn authorization<'a>(
        &'a self,
        selection: &'a AuthenticationSelection,
        resource: AzureCredentialResource,
    ) -> ExecutionFuture<'a, Authorization> {
        Box::pin(
            self.cancellable_scope(move |child| async move {
                ensure!(
                    matches!(child.mode, ExecutionMode::Normal(_)),
                    "credential acquisition cannot recursively request authorization"
                );
                let child = child.with_authentication_lease(selection)?;
                child
                    .with_account_cancellation(move |mut infrastructure| async move {
                        infrastructure.mode = ExecutionMode::NoWorkCacheOrAuthorizationReentry;
                        let result = infrastructure
                            .authentication
                            .authorization(selection, resource, &infrastructure)
                            .await;
                        infrastructure.scoped_provider_result(result)
                    })
                    .await
            })
            .in_current_span(),
        )
    }

    /// Resolve a registry challenge in isolated credential infrastructure.
    /// The provider cannot cache token exchanges as semantic work or recursively
    /// request authorization through the restricted child executor.
    #[track_caller]
    pub fn container_registry_authorization<'a>(
        &'a self,
        selection: &'a AuthenticationSelection,
        challenge: &'a ContainerRegistryBearerChallenge,
    ) -> ExecutionFuture<'a, Authorization> {
        Box::pin(
            self.cancellable_scope(move |child| async move {
                ensure!(
                    matches!(child.mode, ExecutionMode::Normal(_)),
                    "credential acquisition cannot recursively request authorization"
                );
                ensure!(
                    matches!(
                        selection,
                        AuthenticationSelection::AzureBearer(
                            AzureBearerAuthenticationSelection { .. }
                        )
                    ),
                    "Container Registry requires an explicitly tenant-bound bearer selection"
                );
                let child = child.with_authentication_lease(selection)?;
                child
                    .with_account_cancellation(move |mut infrastructure| async move {
                        infrastructure.mode = ExecutionMode::NoWorkCacheOrAuthorizationReentry;
                        let result = infrastructure
                            .authentication
                            .container_registry_authorization(selection, challenge, &infrastructure)
                            .await;
                        infrastructure.scoped_provider_result(result)
                    })
                    .await
            })
            .in_current_span(),
        )
    }

    /// Bind canonical work after admission, retaining one decoded result per key.
    ///
    /// Admission is checked at binding, before cache access, around initialization,
    /// and before returning a result. A denial or identity change while waiting
    /// cannot reuse a previously bound hit or start a retry under the old identity.
    /// The initializer owns its attempt and receives the attempt's child scope;
    /// nested cached requests automatically record their semantic dependencies.
    /// Caller-specific mapping/validation belongs after the returned future.
    /// First polling acquires the selected account until the future finishes or
    /// is dropped. Retirement cancels optional work while linked deferrals finish;
    /// an unpolled binding does not delay retirement or bypass later admission.
    #[track_caller]
    #[allow(
        clippy::too_many_arguments,
        reason = "operation identity, selection, reuse, and initialization are separate contracts"
    )]
    pub fn cached_work<'a, T, F, Fut>(
        &'a self,
        kind: ExecutorKind,
        key: CacheKey,
        owner: CacheOperationOwner,
        selection: &'a AuthenticationSelection,
        fingerprint: NonEmptyString,
        reuse: WorkReuse,
        initialize: F,
    ) -> Result<ExecutionFuture<'a, Arc<T>>>
    where
        T: Send + Sync + 'static,
        F: FnOnce(Self) -> Fut + Send + 'a,
        Fut: Future<Output = Result<WorkOutput<T>>> + Send + 'a,
    {
        self.bind_cached_work(
            kind,
            key,
            owner,
            selection,
            fingerprint,
            reuse,
            move |child, _identity| initialize(child),
        )
    }

    /// Bind canonical work and its raw artifacts to the same admitted identity.
    ///
    /// The initializer receives an entry bound to its active work attempt. Load
    /// disk results through that entry and return [`cloud_terrastodon_cache::LoadedArtifact::decoded`]
    /// so original freshness and invalidation generations survive decoding.
    /// Finish observed artifacts even on decoding failure; publish them only
    /// after canonical acceptance. Publication remains limited to leaf results.
    ///
    /// `ExecuteEveryTime` and zero-validity requests cannot load or publish raw
    /// results for reuse, but may retain inspectable execution artifacts. Disabled
    /// retention suppresses raw disk access independently of decoded memory reuse.
    /// Credential infrastructure cannot enter either general work-cache API.
    /// As with [`Self::cached_work`], polling retains an account lease and applies
    /// retirement cancellation without changing the caller's required deferrals.
    /// Cancellation policy belongs to the caller: use [`Self::deferred`] for work
    /// whose effects, decoding, and artifacts must finish together. Caller-specific
    /// validators and projections run after this future, including on memory hits.
    #[track_caller]
    #[allow(
        clippy::too_many_arguments,
        reason = "identity, auth admission, reuse, raw retention, and initialization are separate contracts"
    )]
    pub fn cached_work_with_artifacts<'a, T, F, Fut>(
        &'a self,
        kind: ExecutorKind,
        key: CacheKey,
        owner: CacheOperationOwner,
        selection: &'a AuthenticationSelection,
        fingerprint: NonEmptyString,
        reuse: WorkReuse,
        retention: ArtifactRetention,
        initialize: F,
    ) -> Result<ExecutionFuture<'a, Arc<T>>>
    where
        T: Send + Sync + 'static,
        F: FnOnce(Self, ArtifactEntry) -> Fut + Send + 'a,
        Fut: Future<Output = Result<WorkOutput<T>>> + Send + 'a,
    {
        let artifact_validity = match reuse {
            WorkReuse::ReusableRead => key.valid_for,
            WorkReuse::ExecuteEveryTime => Duration::ZERO,
        };
        self.bind_cached_work(
            kind,
            key,
            owner,
            selection,
            fingerprint,
            reuse,
            move |child, identity| async move {
                let entry = child.cache.artifacts::<T>(
                    identity.kind,
                    CacheKey {
                        scope: identity.scope,
                        valid_for: artifact_validity,
                    },
                    owner,
                    identity.auth_partition,
                    identity.fingerprint,
                    retention,
                )?;
                let entry = match &child.mode {
                    ExecutionMode::Normal(Some(attempt)) => entry.for_work(attempt)?,
                    // Nonreusable work has no initializer token of its own. Its
                    // zero artifact validity prevents disk substitution too.
                    ExecutionMode::Normal(None) => entry,
                    ExecutionMode::NoWorkCacheOrAuthorizationReentry => {
                        eyre::bail!(
                            "credential infrastructure cannot retain general work artifacts"
                        );
                    }
                };
                initialize(child, entry).await
            },
        )
    }

    /// Execute independent work and return its caller-owned result.
    ///
    /// There is no cache lookup, join, or result retention, so output may borrow
    /// invocation data and need not be `Sync`. A reusable initializer cannot admit
    /// this operation: catching that error still prevents reuse of its ancestors.
    /// Credential infrastructure cannot enter this semantic work boundary.
    ///
    /// The callback receives a linked cancellable scope. Use [`Self::deferred`]
    /// around effectful work and its required completion; caller-specific borrowed
    /// or non-`Send` callbacks can run after awaiting the owned result.
    /// First polling retains an account lease through completion. Retirement cancels
    /// optional callbacks and waits for already admitted deferred work to drain.
    #[track_caller]
    pub fn uncached_work<'a, T, F, Fut>(
        &'a self,
        selection: &'a AuthenticationSelection,
        execute: F,
    ) -> Result<ExecutionFuture<'a, T>>
    where
        T: Send + 'a,
        F: FnOnce(Self) -> Fut + Send + 'a,
        Fut: Future<Output = Result<T>> + Send + 'a,
    {
        let partition = self.admit_uncached_work(selection)?;
        Ok(self.await_account_work(selection, move |child| async move {
            let work = child.cancellable_scope(execute);
            child.await_admitted_work(selection, partition, work).await
        }))
    }

    /// Execute independent work with inspectable artifacts and an owned result.
    ///
    /// This retains the canonical operation/output ownership claim without
    /// requiring `Sync`, allocating an `Arc<T>`, or acquiring an initializer lock.
    /// The artifact key always has zero validity, regardless of requested lifetime:
    /// old disk results cannot replace execution and new outcomes cannot become
    /// reusable selections. Disabled retention suppresses all raw artifact I/O.
    ///
    /// The caller owns canonical decoding and artifact completion within the
    /// callback. Use [`Self::deferred`] when effects and their completion must stay
    /// together. The `'static` output bound identifies the artifact's canonical
    /// type; borrowed outputs without artifacts use [`Self::uncached_work`].
    /// The account lease covers decoding, artifact writes, and the final admission
    /// check; retirement cannot replace the identity during required completion.
    #[track_caller]
    #[allow(
        clippy::too_many_arguments,
        reason = "artifact identity, authentication, retention, and execution are separate contracts"
    )]
    pub fn uncached_work_with_artifacts<'a, T, F, Fut>(
        &'a self,
        kind: ExecutorKind,
        key: CacheKey,
        owner: CacheOperationOwner,
        selection: &'a AuthenticationSelection,
        fingerprint: NonEmptyString,
        retention: ArtifactRetention,
        execute: F,
    ) -> Result<ExecutionFuture<'a, T>>
    where
        T: Send + 'static,
        F: FnOnce(Self, ArtifactEntry) -> Fut + Send + 'a,
        Fut: Future<Output = Result<T>> + Send + 'a,
    {
        let partition = self.admit_uncached_work(selection)?;
        let entry = self.cache.artifacts::<T>(
            kind,
            CacheKey {
                valid_for: Duration::ZERO,
                ..key
            },
            owner,
            partition.clone(),
            fingerprint,
            retention,
        )?;
        Ok(self.await_account_work(selection, move |child| async move {
            let work = child.cancellable_scope(async move |child| {
                if retention != ArtifactRetention::Disabled {
                    child.cache.acquire(child.cancellation()).await?;
                }
                execute(child, entry).await
            });
            child.await_admitted_work(selection, partition, work).await
        }))
    }

    // Cached entry points share coordination and ancestry. The
    // exact admitted identity is carried into the initializer rather than rebuilt
    // by a transport adapter or resolved again after authentication changes.
    #[track_caller]
    #[allow(
        clippy::too_many_arguments,
        reason = "operation identity, selection, reuse, and initialization are separate contracts"
    )]
    fn bind_cached_work<'a, T, F, Fut>(
        &'a self,
        kind: ExecutorKind,
        key: CacheKey,
        owner: CacheOperationOwner,
        selection: &'a AuthenticationSelection,
        fingerprint: NonEmptyString,
        reuse: WorkReuse,
        initialize: F,
    ) -> Result<ExecutionFuture<'a, Arc<T>>>
    where
        T: Send + Sync + 'static,
        F: FnOnce(Self, CacheEntryIdentity) -> Fut + Send + 'a,
        Fut: Future<Output = Result<WorkOutput<T>>> + Send + 'a,
    {
        let (partition, parent) = self.admit_work(selection)?;
        // Ownership/child claims stay synchronous, but an unpolled future must
        // not keep an account active. First polling installs its retained
        // executor before the already-bound spec can invoke this initializer.
        let initialization_executor = Arc::new(OnceLock::<Self>::new());
        let initialization_binding = Arc::clone(&initialization_executor);
        let initialization_partition = partition.clone();
        let identity = CacheEntryIdentity {
            kind,
            scope: key.scope,
            auth_partition: partition.clone(),
            fingerprint,
        };
        let initialization_identity = identity.clone();
        let observation = self
            .observer
            .clone()
            .map(|observer| (observer, identity.clone()));
        let reusable = reuse == WorkReuse::ReusableRead && !key.valid_for.is_zero();
        let spec = self.cache.cached_work(
            identity,
            owner,
            reuse,
            key.valid_for,
            parent,
            &self.cancellation,
            move |attempt, scope| async move {
                let initialization_executor = initialization_executor.get().ok_or_else(|| {
                    eyre::eyre!("cached initializer ran before account admission")
                })?;
                ensure!(
                    initialization_executor.admit(selection)? == initialization_partition,
                    "authentication identity changed before cached work initialization"
                );
                let mut child = initialization_executor.with_cancellation_scope(scope);
                child.mode = ExecutionMode::Normal(attempt);
                let output = initialize(child, initialization_identity).await?;
                ensure!(
                    initialization_executor.admit(selection)? == initialization_partition,
                    "authentication identity changed during cached work initialization"
                );
                Ok(output)
            },
        )?;
        let spec = if let Some((observer, observed_identity)) = observation {
            spec.observe(move |status| {
                if let Err(e) = observer.send(ExecutionEvent::Cache {
                    identity: observed_identity.clone(),
                    status,
                }) {
                    warn!("failed to report execution event: {e:#}");
                }
            })
        } else {
            spec
        };
        Ok(self.await_account_work(selection, move |child| async move {
            if reusable {
                // Another owner may have retired this credential and invalidated
                // its partition while we were waiting for the root.
                child.cache.acquire(child.cancellation()).await?;
                child
                    .scoped_provider_result(child.authentication.validate_cache_reuse(selection))?;
            }
            initialization_binding.set(child.clone()).map_err(|_| {
                eyre::eyre!("cached work account admission was installed more than once")
            })?;
            let spec = spec.with_cancellation_scope(child.cancellation());
            child.await_admitted_work(selection, partition, spec).await
        }))
    }

    // Preserve one admitted credential binding through callbacks and their final
    // admission checks, including direct work callers outside ExecutableRequest.
    // Record cancellation at this boundary too: it may interrupt the body before
    // await_admitted_work gets a chance to poison a reusable ancestor.
    fn await_account_work<'a, T, F, Fut>(
        &'a self,
        selection: &'a AuthenticationSelection,
        execute: F,
    ) -> ExecutionFuture<'a, T>
    where
        T: Send + 'a,
        F: FnOnce(Self) -> Fut + Send + 'a,
        Fut: Future<Output = Result<T>> + Send + 'a,
    {
        Box::pin(
            async move {
                let retained =
                    self.record_semantic_result(self.with_authentication_lease(selection))?;
                self.record_semantic_result(retained.with_account_cancellation(execute).await)
            }
            .in_current_span(),
        )
    }

    // Keep admission and the canonical claim synchronous so track_caller can
    // still identify the operation's binding site, before a future is polled.
    fn admit_work(
        &self,
        selection: &AuthenticationSelection,
    ) -> Result<(AuthPartition, Option<&WorkAttempt>)> {
        let ExecutionMode::Normal(parent) = &self.mode else {
            eyre::bail!("credential infrastructure cannot enter semantic work");
        };
        let partition = self.record_semantic_result(self.admit(selection))?;
        Ok((partition, parent.as_ref()))
    }

    fn admit_uncached_work(&self, selection: &AuthenticationSelection) -> Result<AuthPartition> {
        let (partition, parent) = self.admit_work(selection)?;
        if parent.is_some() {
            // All active cache attempts are reusable initializers. Reject their
            // nonreusable child before callbacks, claims, or artifact I/O, and
            // poison the ancestor even when its caller catches this rejection.
            return self.record_semantic_result(Err(eyre::eyre!(
                "a reusable initializer cannot admit nonreusable semantic child work"
            )));
        }
        Ok(partition)
    }

    fn await_admitted_work<'a, T, F>(
        &'a self,
        selection: &'a AuthenticationSelection,
        partition: AuthPartition,
        work: F,
    ) -> ExecutionFuture<'a, T>
    where
        T: Send + 'a,
        F: IntoFuture<Output = Result<T>>,
        F::IntoFuture: Send + 'a,
    {
        let work = work.into_future();
        Box::pin(
            async move {
                let result = async {
                    ensure!(
                        self.admit(selection)? == partition,
                        "authentication identity changed after binding work"
                    );
                    let value = work.await?;
                    ensure!(
                        self.admit(selection)? == partition,
                        "authentication identity changed while awaiting work"
                    );
                    Ok(value)
                }
                .await;
                self.record_semantic_result(result)
            }
            .in_current_span(),
        )
    }

    /// Run two operations with linked child executors and drain them on failure.
    ///
    /// Each factory must use its supplied executor, which retains authentication
    /// and cache ancestry while receiving its own cancellation scope. The first
    /// observed error cancels only this group; the original error returns after
    /// every branch has stopped or finished its required completion.
    ///
    /// See [`crate::join2`] for parent cancellation and explicit-drop limitations.
    /// Use that scope-only function when execution resources are unnecessary.
    #[track_caller]
    pub fn join2<A, FutureA, OutputA, B, FutureB, OutputB, E>(
        &self,
        a: A,
        b: B,
    ) -> impl Future<Output = Result<(OutputA, OutputB), E>>
    + use<A, FutureA, OutputA, B, FutureB, OutputB, E>
    where
        A: FnOnce(Self) -> FutureA,
        FutureA: IntoFuture<Output = Result<OutputA, E>>,
        B: FnOnce(Self) -> FutureB,
        FutureB: IntoFuture<Output = Result<OutputB, E>>,
        E: From<CancellationError>,
    {
        let first = self.clone();
        let second = self.clone();
        scoped_join::join2(
            &self.cancellation,
            move |scope| a(first.with_cancellation_scope(scope)),
            move |scope| b(second.with_cancellation_scope(scope)),
        )
    }

    /// Run three operations with linked child executors and drain them on failure.
    ///
    /// This follows [`Self::join2`]'s cancellation and ownership contract. Each
    /// operation must use its supplied child executor; callers must retain the
    /// returned future until it finishes draining required completion.
    #[track_caller]
    pub fn join3<A, FutureA, OutputA, B, FutureB, OutputB, C, FutureC, OutputC, E>(
        &self,
        a: A,
        b: B,
        c: C,
    ) -> impl Future<Output = Result<(OutputA, OutputB, OutputC), E>>
    + use<A, FutureA, OutputA, B, FutureB, OutputB, C, FutureC, OutputC, E>
    where
        A: FnOnce(Self) -> FutureA,
        FutureA: IntoFuture<Output = Result<OutputA, E>>,
        B: FnOnce(Self) -> FutureB,
        FutureB: IntoFuture<Output = Result<OutputB, E>>,
        C: FnOnce(Self) -> FutureC,
        FutureC: IntoFuture<Output = Result<OutputC, E>>,
        E: From<CancellationError>,
    {
        let first = self.clone();
        let second = self.clone();
        let third = self.clone();
        scoped_join::join3(
            &self.cancellation,
            move |scope| a(first.with_cancellation_scope(scope)),
            move |scope| b(second.with_cancellation_scope(scope)),
            move |scope| c(third.with_cancellation_scope(scope)),
        )
    }

    /// Run 4 operations under [`Self::join2`]'s cancellation and draining contract.
    #[track_caller]
    pub fn join4<
        A,
        Future1,
        Output1,
        B,
        Future2,
        Output2,
        C,
        Future3,
        Output3,
        D,
        Future4,
        Output4,
        E,
    >(
        &self,
        a: A,
        b: B,
        c: C,
        d: D,
    ) -> impl Future<Output = Result<(Output1, Output2, Output3, Output4), E>>
    + use<
        A,
        Future1,
        Output1,
        B,
        Future2,
        Output2,
        C,
        Future3,
        Output3,
        D,
        Future4,
        Output4,
        E,
    >
    where
        A: FnOnce(Self) -> Future1,
        Future1: IntoFuture<Output = Result<Output1, E>>,
        B: FnOnce(Self) -> Future2,
        Future2: IntoFuture<Output = Result<Output2, E>>,
        C: FnOnce(Self) -> Future3,
        Future3: IntoFuture<Output = Result<Output3, E>>,
        D: FnOnce(Self) -> Future4,
        Future4: IntoFuture<Output = Result<Output4, E>>,
        E: From<CancellationError>,
    {
        let a_parent = self.clone();
        let b_parent = self.clone();
        let c_parent = self.clone();
        let d_parent = self.clone();
        scoped_join::join4(
            &self.cancellation,
            move |scope| a(a_parent.with_cancellation_scope(scope)),
            move |scope| b(b_parent.with_cancellation_scope(scope)),
            move |scope| c(c_parent.with_cancellation_scope(scope)),
            move |scope| d(d_parent.with_cancellation_scope(scope)),
        )
    }

    /// Run 5 operations under [`Self::join2`]'s cancellation and draining contract.
    #[track_caller]
    pub fn join5<
        A,
        Future1,
        Output1,
        B,
        Future2,
        Output2,
        C,
        Future3,
        Output3,
        D,
        Future4,
        Output4,
        F,
        Future5,
        Output5,
        E,
    >(
        &self,
        a: A,
        b: B,
        c: C,
        d: D,
        e: F,
    ) -> impl Future<Output = Result<(Output1, Output2, Output3, Output4, Output5), E>>
    + use<
        A,
        Future1,
        Output1,
        B,
        Future2,
        Output2,
        C,
        Future3,
        Output3,
        D,
        Future4,
        Output4,
        F,
        Future5,
        Output5,
        E,
    >
    where
        A: FnOnce(Self) -> Future1,
        Future1: IntoFuture<Output = Result<Output1, E>>,
        B: FnOnce(Self) -> Future2,
        Future2: IntoFuture<Output = Result<Output2, E>>,
        C: FnOnce(Self) -> Future3,
        Future3: IntoFuture<Output = Result<Output3, E>>,
        D: FnOnce(Self) -> Future4,
        Future4: IntoFuture<Output = Result<Output4, E>>,
        F: FnOnce(Self) -> Future5,
        Future5: IntoFuture<Output = Result<Output5, E>>,
        E: From<CancellationError>,
    {
        let a_parent = self.clone();
        let b_parent = self.clone();
        let c_parent = self.clone();
        let d_parent = self.clone();
        let e_parent = self.clone();
        scoped_join::join5(
            &self.cancellation,
            move |scope| a(a_parent.with_cancellation_scope(scope)),
            move |scope| b(b_parent.with_cancellation_scope(scope)),
            move |scope| c(c_parent.with_cancellation_scope(scope)),
            move |scope| d(d_parent.with_cancellation_scope(scope)),
            move |scope| e(e_parent.with_cancellation_scope(scope)),
        )
    }

    /// Automatically cancellable child work sharing the parent's cancellation intent.
    #[track_caller]
    pub fn cancellable_scope<C, F, T, E>(
        &self,
        factory: C,
    ) -> impl Future<Output = Result<T, E>> + use<C, F, T, E>
    where
        C: FnOnce(Self) -> F,
        F: IntoFuture<Output = Result<T, E>>,
        E: From<CancellationError>,
    {
        let parent = self.clone();
        self.cancellation
            .cancellable_scope(move |scope| factory(parent.with_cancellation_scope(scope)))
    }

    /// Linked child work with its own cancellation signal.
    ///
    /// Cancelling the returned token affects this child and its descendants,
    /// while parent cancellation still propagates. The future owns its executor
    /// clone and preserves cache ancestry and authentication restrictions.
    #[track_caller]
    pub fn cancellable_child_scope<C, F, T, E>(
        &self,
        factory: C,
    ) -> (
        CancellationToken,
        impl Future<Output = Result<T, E>> + use<C, F, T, E>,
    )
    where
        C: FnOnce(Self) -> F,
        F: IntoFuture<Output = Result<T, E>>,
        E: From<CancellationError>,
    {
        let parent = self.clone();
        self.cancellation
            .cancellable_child_scope(move |scope| factory(parent.with_cancellation_scope(scope)))
    }

    /// Cooperative child work whose owner must run checkpoints and shutdown.
    #[track_caller]
    pub fn with_async_scope<C, F, T, E>(
        &self,
        factory: C,
    ) -> impl Future<Output = Result<T, E>> + use<C, F, T, E>
    where
        C: FnOnce(Self) -> F,
        F: IntoFuture<Output = Result<T, E>>,
        E: From<CancellationError>,
    {
        let parent = self.clone();
        self.cancellation
            .with_async_scope(move |scope| factory(parent.with_cancellation_scope(scope)))
    }

    /// Cooperative child work with an independent cancellation signal.
    ///
    /// Once admitted, the callback owns shutdown and draining required work.
    /// Its cancellation signal leaves the parent and sibling jobs unaffected.
    #[track_caller]
    pub fn with_async_child_scope<C, F, T, E>(
        &self,
        factory: C,
    ) -> (
        CancellationToken,
        impl Future<Output = Result<T, E>> + use<C, F, T, E>,
    )
    where
        C: FnOnce(Self) -> F,
        F: IntoFuture<Output = Result<T, E>>,
        E: From<CancellationError>,
    {
        let parent = self.clone();
        self.cancellation
            .with_async_child_scope(move |scope| factory(parent.with_cancellation_scope(scope)))
    }

    /// Protected new work; cancellation admission is owned by the supplied scope.
    #[track_caller]
    pub fn deferred<C, F, T, E>(
        &self,
        explanation: impl Into<String>,
        factory: C,
    ) -> impl Future<Output = Result<T, E>>
    where
        C: FnOnce(Self) -> F,
        F: IntoFuture<Output = Result<T, E>>,
        E: From<CancellationError>,
    {
        let parent = self.clone();
        self.cancellation.deferred(explanation, move |scope| {
            factory(parent.with_cancellation_scope(scope))
        })
    }

    /// Cleanup already owed, admitted even after cancellation was requested.
    #[track_caller]
    pub fn finish_required<C, F, T, E>(
        &self,
        explanation: impl Into<String>,
        factory: C,
    ) -> impl Future<Output = Result<T, E>>
    where
        C: FnOnce(Self) -> F,
        F: IntoFuture<Output = Result<T, E>>,
        E: From<CancellationError>,
    {
        let parent = self.clone();
        self.cancellation
            .finish_required(explanation, move |scope| {
                factory(parent.with_cancellation_scope(scope))
            })
    }

    /// Bind execution to a child scope supplied by an owning coordinator.
    ///
    /// Authentication, cache ownership, observation, and execution restrictions
    /// are preserved. Keep the returned executor within the callback or future
    /// that owns the supplied scope; cloning a scope does not extend its lifetime.
    pub fn with_cancellation_scope(&self, cancellation: CancellationScope) -> Self {
        Self {
            cancellation,
            ..self.clone()
        }
    }

    // Validation may fail before the low cache admits a child or after it has
    // accepted a result. Catching that error must not make a fallback reusable.
    fn record_semantic_result<T>(&self, result: Result<T>) -> Result<T> {
        if let Err(error) = result {
            if let ExecutionMode::Normal(Some(attempt)) = &self.mode
                && let Err(reuse_error) = attempt.prevent_reuse()
            {
                return Err(error.wrap_err(format!(
                    "could not prevent reuse after semantic work failed: {reuse_error:#}"
                )));
            }
            return Err(error);
        }
        result
    }
}

#[cfg(test)]
mod account_scope_tests {
    use super::*;
    use crate::TestAuthenticationProvider;
    use cloud_terrastodon_auth_types::CloudTerrastodonAccountCredential;
    use cloud_terrastodon_auth_types::CloudTerrastodonAccountProfile;
    use std::sync::atomic::Ordering;

    #[tokio::test]
    async fn rejects_hidden_selectors_and_admission_before_the_provider() -> Result<()> {
        let tenant_id = "00000000-0000-0000-0000-000000000001".parse()?;
        let other_tenant = "00000000-0000-0000-0000-000000000002".parse()?;
        let profile = CloudTerrastodonAccountProfile::new(
            "00000000-0000-0000-0000-000000000003".parse()?,
            "selected".parse()?,
            CloudTerrastodonAccountCredential::AzureCli { tenant_id },
        );
        let allowed = profile.azure_bearer_selection(AuthSource::Auto)?;
        let other_account = AzureBearerAuthenticationSelection {
            account_id: "00000000-0000-0000-0000-000000000004".parse()?,
            ..allowed
        };
        let hidden = AuthenticationSelection::AzureBearer(other_account);
        let provider = Arc::new(TestAuthenticationProvider::offline("account-scope")?);

        CancellationToken::new()
            .with_async_scope(async |cancellation| {
                let executor = CloudTerrastodonExecutor::new(
                    WorkCache::temporary()?,
                    provider.clone(),
                    cancellation,
                );
                let scoped =
                    executor.with_account_scope(CloudTerrastodonAccountScope::from(&profile));
                for guess in ["another", "never-registered"] {
                    assert_eq!(
                        scoped
                            .resolve_azure_authentication(tenant_id, Some(guess), AuthSource::Auto)
                            .unwrap_err()
                            .to_string(),
                        "account is unavailable in demo mode",
                    );
                }
                assert_eq!(
                    scoped
                        .resolve_azure_authentication(
                            other_tenant,
                            Some("selected"),
                            AuthSource::Auto
                        )
                        .unwrap_err()
                        .to_string(),
                    "tenant is unavailable in demo mode",
                );
                scoped
                    .cancellable_scope(async |child| {
                        assert!(child.with_authentication_lease(&hidden).is_err());
                        assert_eq!(provider.admissions.load(Ordering::SeqCst), 0);
                        child.admit(&AuthenticationSelection::AzureBearer(allowed))?;
                        child.admit(&AuthenticationSelection::Anonymous)?;
                        eyre::Ok(())
                    })
                    .await?;
                executor.admit(&hidden)?;
                eyre::Ok(())
            })
            .await
    }

    #[tokio::test]
    async fn stop_after_duration_cancels_child_and_clamps_to_tighter_host_permit_cap() -> Result<()>
    {
        use crate::OperationAuthorizationScope;
        use cloud_terrastodon_registry::TransitiveActionSubspaceSnapshot;
        use uuid::Uuid;

        let provider = Arc::new(TestAuthenticationProvider::offline("stop-after-timeout")?);
        CancellationToken::new()
            .with_async_scope(async |cancellation| {
                let executor = CloudTerrastodonExecutor::new(
                    WorkCache::temporary()?,
                    provider.clone(),
                    cancellation,
                );

                // Stage timeout cancels long-running work with a diagnostic naming the duration
                // while leaving the parent executor uncancelled.
                let err = executor
                    .with_stop_after_duration(
                        Duration::from_millis(25),
                        "25ms",
                        "azure resource-group list",
                        async |child| {
                            tokio::time::sleep(Duration::from_secs(5)).await;
                            child.cancellation().bail_if_cancelled()?;
                            eyre::Ok(())
                        },
                    )
                    .await
                    .expect_err("stage timeout must cancel long-running child work");
                let text = format!("{err:#}");
                assert!(
                    text.contains("--stop-after-duration 25ms"),
                    "expected diagnostic naming duration, got: {text}"
                );
                assert!(
                    !executor.cancellation().is_cancelled(),
                    "stage timeout must not cancel parent executor"
                );

                // A tighter host permit execution_timeout monotonically clamps a looser stage request.
                let mut permitted_executor = executor.clone();
                permitted_executor.active_permits.push(Arc::new(
                    OperationAuthorizationPermitDetails {
                        pipeline_match: None,
                        resource_grants: Vec::new(),
                        granted_by: None,
                        review_tx_id: None,
                        permit_id: Uuid::new_v4(),
                        operation: "azure resource-group list".to_owned(),
                        scope: OperationAuthorizationScope::Turn(Uuid::new_v4().to_string()),
                        granted_at: Timestamp::now(),
                        grant_timespan: None,
                        max_uses: None,
                        execution_timeout: Some(Duration::from_millis(25)),
                        argument_match: crate::OperationAuthorizationArgumentMatch::AnyArguments,
                        approved_subspace_snapshot: TransitiveActionSubspaceSnapshot {
                            operation: "azure resource-group list".to_owned(),
                            subspace: "read".to_owned(),
                            direct_effects: Vec::new(),
                            children: Vec::new(),
                        },
                        rule_id: None,
                        note: None,
                    },
                ));
                let clamped = permitted_executor
                    .with_stop_after_duration(
                        Duration::from_secs(30),
                        "30s",
                        "azure resource-group list",
                        async |child| {
                            tokio::time::sleep(Duration::from_secs(5)).await;
                            child.cancellation().bail_if_cancelled()?;
                            eyre::Ok(())
                        },
                    )
                    .await
                    .expect_err("tighter host permit cap must clamp looser stage timeout");
                let clamped_text = format!("{clamped:#}");
                assert!(
                    clamped_text.contains("clamped from --stop-after-duration 30s"),
                    "expected host-cap clamping diagnostic, got: {clamped_text}"
                );
                eyre::Ok(())
            })
            .await
    }
}
