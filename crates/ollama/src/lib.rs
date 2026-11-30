//! Typed Ollama requests and conversations with explicitly selected tools.

mod ollama_chat_request;
mod ollama_conversation;
mod ollama_current_time_request;
mod ollama_demo_tool;
mod ollama_echo_input;
mod ollama_model_list_request;

pub use ollama_chat_request::OllamaChatRequest;
pub use ollama_conversation::OllamaConversation;
pub use ollama_model_list_request::OllamaModelListRequest;
