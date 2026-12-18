use cloud_terrastodon_execution::DenyContinuationMode;
use cloud_terrastodon_execution::OperationAuthorizationDenyDetails;

/// A reply belongs only to the suspended invocation. A grant still needs
/// admission against the current policy when its waiter wakes.
#[derive(Debug)]
pub(crate) enum NotebookReviewOutcome {
    Granted,
    Denied {
        details: Box<OperationAuthorizationDenyDetails>,
        continuation: DenyContinuationMode,
    },
}
