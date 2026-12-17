use facet::Facet;
#[derive(Debug, Clone, Default, Facet)]
#[cfg_attr(debug_assertions, facet(deny_unknown_fields))]
pub struct ChatLimits {
    #[facet(default)]
    pub auto_meter: bool,
    #[facet(default)]
    pub threshold_percent: Option<u8>,
    pub context_tokens: Option<u64>,
    /// Absent inherits the model or global sharing limit. Zero shares no payload.
    #[facet(default,skip_serializing_if=Option::is_none)]
    pub share_tokens: Option<u64>,
}
impl super::ChatSnapshot {
    pub fn resolved_limits(&self, policy: &crate::AgentApprovalPolicy) -> ChatLimits {
        let model = policy.model_defaults(self.status.model.as_str());
        ChatLimits {
            auto_meter: self.limits.auto_meter,
            threshold_percent: self.limits.threshold_percent,
            context_tokens: self.limits.context_tokens.or(model.context_tokens),
            share_tokens: self.limits.share_tokens.or(Some(
                model
                    .max_result_tokens
                    .unwrap_or(policy.settings.max_result_tokens) as u64,
            )),
        }
    }
}
