//! Explicit runtime resources and bounded execution for data-only requests.
//!
//! The application supplies a cache, authentication provider, and an already
//! owned cancellation scope. Request inspection and construction perform no I/O.
//! Credential implementations and production transport adapters live above this
//! crate; neither they nor registry invocation are dependencies here.

mod stream_batch;
mod stream_cursor;
mod stream_end;
mod stream_history;
mod stream_log;
mod stream_writer;
pub use stream_batch::StreamBatch;
pub use stream_cursor::StreamCursor;
pub use stream_end::StreamEnd;
pub use stream_history::StreamHistory;
pub use stream_writer::StreamWriter;
mod page_handler;
pub use page_handler::has_page_handler;
pub use page_handler::publish_page;
pub use page_handler::with_page_handler;
mod anonymous_authentication_provider;
mod approved_invocation;
mod argument_canonicalizer;
mod argument_presentation_choice;
mod authentication_provider;
mod cache_invalidatable_request;
mod canonical_operation_arguments;
mod canonicalized_argument;
mod canonicalized_operation_arguments;
mod cloud_terrastodon_executor;
mod collection_progress;
mod concurrent_iterator_ext;
mod executable_request;
mod execution_event;
mod execution_mode;
mod execution_origin;
mod gitea_command_session;
mod invocation_plan;
mod map_concurrent;
mod observed_request_execution;
mod operation;
mod operation_authentication;
mod operation_authorization_argument_match;
mod operation_authorization_ask_details;
mod operation_authorization_decision;
mod operation_authorization_decision_log;
mod operation_authorization_decision_log_entry;
mod operation_authorization_decision_log_state;
mod operation_authorization_decision_request;
mod operation_authorization_decision_response;
mod operation_authorization_deny_details;
mod operation_authorization_permit_details;
mod operation_authorization_policy;
mod operation_authorization_scope;
mod operation_authorization_scope_context;
mod operation_authorization_stale_permit;
mod optional_jiff_span_proxy;
mod presented_argument_slot;
mod presented_operation_arguments;
mod read_only_authorization_policy;
mod request_execution;
mod resolved_authentication_scope;
mod scoped_join;
#[cfg(any(test, feature = "test-support"))]
mod test_authentication_provider;
#[cfg(any(test, feature = "test-support"))]
mod unreachable_authentication_provider;

#[doc(hidden)]
pub use cloud_terrastodon_registry as __registry;
#[doc(hidden)]
pub use cloud_terrastodon_registry::__linkme;

pub use anonymous_authentication_provider::AnonymousAuthenticationProvider;
pub use argument_canonicalizer::ArgumentCanonicalizeFn;
pub use argument_canonicalizer::ArgumentCanonicalizer;
pub use argument_canonicalizer::collect_argument_shapes;
pub use argument_canonicalizer::start_canonicalizing_arguments;
pub use argument_presentation_choice::ArgumentPresentationChoice;
pub use authentication_provider::AuthenticationProvider;
pub use cache_invalidatable_request::CacheInvalidatableRequest;
pub use canonical_operation_arguments::CanonicalOperationArguments;
pub use canonicalized_argument::CanonicalizedArgument;
pub use canonicalized_operation_arguments::CanonicalizedOperationArguments;
pub use cloud_terrastodon_executor::CloudTerrastodonExecutor;
pub use cloud_terrastodon_registry::ExecutionFuture;
pub use cloud_terrastodon_registry::InvocationDenied;
pub use collection_progress::CollectionProgress;
pub use concurrent_iterator_ext::ConcurrentIteratorExt;
pub use executable_request::ExecutableRequest;
pub use execution_event::ExecutionEvent;
pub use execution_origin::ExecutionOrigin;
pub use facet_reflect::Peek;
pub use gitea_command_session::GiteaCommandSession;
pub use invocation_plan::InvocationPlan;
pub use observed_request_execution::ObservedRequestExecution;
pub use operation::Operation;
pub use operation::action_subspace_ref;
pub use operation::operation_snapshot;
pub use operation_authentication::OperationAuthentication;
pub use operation_authorization_argument_match::OperationAuthorizationArgumentMatch;
pub use operation_authorization_ask_details::OperationAuthorizationAskDetails;
pub use operation_authorization_decision::OperationAuthorizationDecision;
pub use operation_authorization_decision_log::OperationAuthorizationDecisionLog;
pub use operation_authorization_decision_log_entry::OperationAuthorizationDecisionLogEntry;
pub use operation_authorization_decision_request::OperationAuthorizationDecisionRequest;
pub use operation_authorization_decision_response::OperationAuthorizationDecisionResponse;
pub use operation_authorization_deny_details::OperationAuthorizationDenyDetails;
pub use operation_authorization_permit_details::OperationAuthorizationPermitDetails;
pub use operation_authorization_policy::OperationAuthorizationPolicy;
pub use operation_authorization_scope::OperationAuthorizationScope;
pub use operation_authorization_scope_context::OperationAuthorizationScopeContext;
pub use operation_authorization_stale_permit::OperationAuthorizationStalePermit;
pub use optional_jiff_span_proxy::OptionalJiffSpanProxy;
pub use presented_argument_slot::PresentedArgumentSlot;
pub use presented_operation_arguments::PresentedOperationArguments;
pub use read_only_authorization_policy::ReadOnlyAuthorizationPolicy;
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
