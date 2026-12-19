use crate::OllamaChatDebugInfo;
use crate::OllamaLogprob;
use crate::OllamaMessage;
use crate::OllamaModelName;
use crate::OllamaRemoteHostUrl;
use crate::ollama_duration_nanoseconds_proxy::OllamaDurationNanosecondsProxy;
use arbitrary::Arbitrary;
use facet::Facet;
use jiff::Timestamp;
use std::time::Duration;

/// A complete response or one streamed frame from [`POST /api/chat`](https://docs.ollama.com/api/chat).
///
/// Ollama supplies durations in nanoseconds and emits the usage fields on
/// the final frame when available.
#[derive(Debug, Clone, PartialEq, Arbitrary, Facet)]
#[cfg_attr(debug_assertions, facet(deny_unknown_fields))]
pub struct OllamaChatResponse {
    pub model: OllamaModelName,
    pub created_at: Timestamp,
    pub message: OllamaMessage,
    pub done: bool,
    #[facet(default, skip_serializing_if = Option::is_none)]
    pub done_reason: Option<String>,
    #[facet(default, skip_serializing_if = Option::is_none)]
    pub remote_model: Option<OllamaModelName>,
    #[facet(default, skip_serializing_if = Option::is_none)]
    pub remote_host: Option<OllamaRemoteHostUrl>,
    #[facet(default, skip_serializing_if = Option::is_none, proxy = OllamaDurationNanosecondsProxy)]
    pub total_duration: Option<Duration>,
    #[facet(default, skip_serializing_if = Option::is_none, proxy = OllamaDurationNanosecondsProxy)]
    pub load_duration: Option<Duration>,
    #[facet(default, skip_serializing_if = Option::is_none)]
    pub prompt_eval_count: Option<u64>,
    #[facet(default, skip_serializing_if = Option::is_none)]
    pub prompt_eval_cached_count: Option<u64>,
    #[facet(default, skip_serializing_if = Option::is_none, proxy = OllamaDurationNanosecondsProxy)]
    pub prompt_eval_duration: Option<Duration>,
    #[facet(default, skip_serializing_if = Option::is_none)]
    pub eval_count: Option<u64>,
    #[facet(default, skip_serializing_if = Option::is_none, proxy = OllamaDurationNanosecondsProxy)]
    pub eval_duration: Option<Duration>,
    #[facet(rename = "_debug_info", default, skip_serializing_if = Option::is_none)]
    pub debug_info: Option<OllamaChatDebugInfo>,
    #[facet(default, skip_serializing_if = Vec::is_empty)]
    pub logprobs: Vec<OllamaLogprob>,
}

cloud_terrastodon_registry::register_thing!(OllamaChatResponse);
cloud_terrastodon_registry::register_arbitrary!(OllamaChatResponse);
