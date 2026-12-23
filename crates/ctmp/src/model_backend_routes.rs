/// Command paths within a CTMP mod that implement the shared model backend contract.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ModelBackendRoutes {
    pub list_command_path: Vec<String>,
    pub chat_command_path: Vec<String>,
}
