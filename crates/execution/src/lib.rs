//! Explicit runtime resources and bounded execution for data-only requests.
//!
//! The application supplies a cache, authentication provider, and an already
//! owned cancellation scope. Request inspection and construction perform no I/O.
//! Credential implementations and production transport adapters live above this
//! crate; neither they nor registry invocation are dependencies here.

mod agent_argument_rule;
mod anonymous_authentication_provider;
mod approved_invocation;
mod authentication_provider;
mod cache_invalidatable_request;
mod cloud_terrastodon_executor;
mod collection_progress;
mod concurrent_iterator_ext;
mod executable_request;
mod execution_event;
mod execution_future;
mod execution_mode;
mod execution_origin;
mod invocation_plan;
mod invocation_policy;
mod map_concurrent;
mod observed_request_execution;
mod operation;
mod operation_authentication;
mod request_execution;
mod resolved_authentication_scope;
mod scoped_join;
#[cfg(any(test, feature = "test-support"))]
mod test_authentication_provider;
#[cfg(any(test, feature = "test-support"))]
mod unreachable_authentication_provider;

pub use agent_argument_rule::AgentArgumentRule;
pub use anonymous_authentication_provider::AnonymousAuthenticationProvider;
pub use authentication_provider::AuthenticationProvider;
pub use cache_invalidatable_request::CacheInvalidatableRequest;
pub use cloud_terrastodon_executor::CloudTerrastodonExecutor;
pub use cloud_terrastodon_registry::InvocationDenied;
pub use collection_progress::CollectionProgress;
pub use concurrent_iterator_ext::ConcurrentIteratorExt;
pub use executable_request::ExecutableRequest;
pub use execution_event::ExecutionEvent;
pub use execution_future::ExecutionFuture;
pub use execution_origin::ExecutionOrigin;
pub use facet_reflect::Peek;
pub use invocation_plan::InvocationPlan;
pub use invocation_policy::InvocationPolicy;
pub use observed_request_execution::ObservedRequestExecution;
pub use operation::Operation;
pub use operation::action_subspace_ref;
pub use operation::operation_snapshot;
pub use operation_authentication::OperationAuthentication;
pub use request_execution::RequestExecution;
pub use resolved_authentication_scope::ResolvedAuthenticationScope;
pub use scoped_join::join2;
pub use scoped_join::join3;
pub use scoped_join::join4;
pub use scoped_join::join5;
#[cfg(any(test, feature = "test-support"))]
pub use test_authentication_provider::TestAuthenticationProvider;
#[cfg(any(test, feature = "test-support"))]
pub use unreachable_authentication_provider::UnreachableAuthenticationProvider;
mod gitea_command_session;
pub use gitea_command_session::GiteaCommandSession;
