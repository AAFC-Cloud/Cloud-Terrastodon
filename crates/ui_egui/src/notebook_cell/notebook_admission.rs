use cloud_terrastodon_execution::OperationAuthorizationDecisionLog;
use cloud_terrastodon_shell::CommandProfile;

/// Only a manual launch can ask a user to approve suspended calls.
pub(super) enum NotebookAdmission {
    Automatic(CommandProfile, OperationAuthorizationDecisionLog),
    Manual(CommandProfile, OperationAuthorizationDecisionLog),
    #[cfg(test)]
    Test,
}
