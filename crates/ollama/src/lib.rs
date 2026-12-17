//! Typed Ollama requests and conversations with explicitly selected tools.

mod ollama_turn_error;
pub use ollama_turn_error::OllamaTurnError;
mod ollama_chat_request;
mod ollama_connection_refused;
mod ollama_context;
mod ollama_conversation;
mod ollama_model_list_request;
mod ollama_model_show_request;
mod ollama_pending_turn;
mod ollama_prompt_too_long;
mod ollama_running_model_list_request;
mod ollama_server_start_request;
mod ollama_tool_handler;
mod ollama_tool_outcome;
pub use ollama_chat_request::OllamaChatRequest;
pub use ollama_connection_refused::ollama_connection_refused;
pub use ollama_context::OllamaContext;
pub use ollama_conversation::OllamaConversation;
pub use ollama_model_list_request::OllamaModelListRequest;
pub use ollama_model_show_request::OllamaModelShowRequest;
pub use ollama_prompt_too_long::OllamaPromptTooLong;
pub use ollama_running_model_list_request::OllamaRunningModelListRequest;
pub use ollama_server_start_request::OllamaServerStartRequest;
pub use ollama_tool_handler::OllamaToolHandler;
pub use ollama_tool_outcome::OllamaToolOutcome;
