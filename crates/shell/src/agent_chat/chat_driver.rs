use super::chat_review::ChatReview;
use super::*;
use crate::{
    AgentApprovalRule as Rule, AgentApprovalStore, AgentApprovalTarget as Target,
    AgentChatThreadId, ShellToolResults,
};
use cloud_terrastodon_execution::{CloudTerrastodonExecutor, ExecutionOrigin};
use cloud_terrastodon_ollama::{OllamaChatRequest, OllamaModelListRequest};
use cloud_terrastodon_ollama_types::*;
use eyre::{Result, ensure, eyre};
use std::time::Duration;

impl ChatStore {
    pub fn tools(rules: &AgentApprovalStore) -> Result<Vec<OllamaToolDefinition>> {
        Self::tools_for(&rules.load()?)
    }
    pub(super) fn tools_for(
        policy: &crate::AgentApprovalPolicy,
    ) -> Result<Vec<OllamaToolDefinition>> {
        if policy.rule(&Target::ShellTool) == Rule::Deny {
            return Ok(vec![]);
        }
        Ok(vec![OllamaToolDefinition{
            kind:OllamaToolKind::Function,
            function:OllamaToolFunctionDefinition{
                name:Target::SHELL_TOOL_NAME.parse()?,
                description:"Run one Cloud Terrastodon typed shell pipeline. Use CT commands only. Bash syntax, redirection and external utilities are unsupported. Azure DevOps pipelines are build definitions. Start with help azure dev-ops build definition list and ask for missing scope. Use help list --short | find TERM for discovery, help COMMAND for usage. Azure operations need explicit --tenant and --account. Ask if the identity, organization or project is unclear. Use select and limit for compact results. Inspect your chat via agent chat status CHAT_ID, agent chat tool call list CHAT_ID or agent chat limits show CHAT_ID.".into(),
                parameters:facet_json::from_str(r#"{"type":"object","properties":{"command":{"type":"string"}},"required":["command"],"additionalProperties":false}"#)?,
            }
        }])
    }

    async fn request(
        chat: &ChatSnapshot,
        rules: &AgentApprovalStore,
        executor: &CloudTerrastodonExecutor,
    ) -> Result<OllamaChatBody> {
        let model = OllamaModelListRequest {
            server: OllamaServerUrl::local()?,
        }
        .resolve_local_model(&chat.status.model, executor)
        .await?;
        Self::request_body(chat, model, &rules.load()?)
    }
    pub(super) fn request_body(
        chat: &ChatSnapshot,
        model: OllamaModelName,
        policy: &crate::AgentApprovalPolicy,
    ) -> Result<OllamaChatBody> {
        let prompt = chat.model_system_prompt();
        let mut messages = vec![OllamaMessage::new(OllamaMessageRole::System, prompt)];
        messages.extend(chat.messages.iter().map(|m| m.message.clone()));
        Ok(OllamaChatBody {
            model,
            messages,
            stream: true,
            tools: Self::tools_for(policy)?,
            options: chat
                .resolved_limits(policy)
                .context_tokens
                .map(|n| OllamaChatOptions { num_ctx: Some(n) }),
        })
    }
    fn progress(
        &self,
        id: AgentChatThreadId,
        revision: Option<u64>,
        p: ChatProgress,
    ) -> Result<ChatSnapshot> {
        self.append(
            id,
            revision,
            ExecutionOrigin::Agent,
            ChatChange::Progress(p),
        )
    }
    pub async fn drive(
        &self,
        id: AgentChatThreadId,
        rules: &AgentApprovalStore,
        executor: &CloudTerrastodonExecutor,
        results: &ShellToolResults,
        mode: ChatDriveMode,
    ) -> Result<ChatStatus> {
        use ChatProgress as P;
        use ChatState as S;
        let one = matches!(mode, ChatDriveMode::Step);
        let follow = matches!(mode, ChatDriveMode::Wait { follow: true, .. });
        let yield_on_approval = !matches!(
            mode,
            ChatDriveMode::Wait {
                yield_on_approval: false,
                ..
            }
        );
        ensure!(
            executor.scope_context().thread_id.as_deref() != Some(id.to_string().as_str()),
            "A tool cannot drive its own chat"
        );
        // Observers briefly probe the lock. Allow that probe to finish before
        // concluding that a different persistent driver owns this chat.
        let mut contention = 0;
        let _owner = loop {
            executor.cancellation().bail_if_cancelled()?;
            if let Some(owner) = self.try_claim(id)? {
                break owner;
            }
            if follow && contention < 3 {
                contention += 1;
                tokio::time::sleep(Duration::from_millis(25)).await;
                continue;
            }
            ensure!(!one && !follow, "Another client owns {id}");
            let status = self.snapshot(id)?.status;
            if matches!(mode, ChatDriveMode::Gui)
                || status.paused
                || (status.state.blocked() && yield_on_approval)
                || (status.state.terminal() && status.pending == 0 && !follow)
            {
                return Ok(status);
            }
            tokio::time::sleep(Duration::from_millis(150)).await;
        };
        loop {
            executor.cancellation().bail_if_cancelled()?;
            let chat = self.snapshot(id)?;
            if let Some(driver) = chat.driver {
                ensure!(
                    executor.scope_context().notebook_id.as_deref()
                        == Some(driver.to_string().as_str()),
                    "Chat assigned to notebook {driver}. Use driver reset to release it."
                );
            }
            if chat.status.paused {
                return Ok(chat.status);
            }
            let rev = chat.status.revision;
            let mut expected = Some(rev);
            let change = match chat.status.state.clone() {
                S::Idle | S::Failed(_) | S::Cancelled | S::Interrupted => {
                    let Some(entry) = chat.queue.first() else {
                        if follow && matches!(chat.status.state, S::Idle) {
                            self.watch(id, rev, executor).await?;
                            continue;
                        }
                        return Ok(chat.status);
                    };
                    let next = self.append(
                        id,
                        expected,
                        executor.origin(),
                        ChatChange::Delivered(entry.message.id),
                    )?;
                    if one {
                        return Ok(next.status);
                    }
                    continue;
                }
                S::AwaitingApproval { .. } | S::AwaitingDisclosure { .. } => {
                    if yield_on_approval || one {
                        return Ok(chat.status);
                    }
                    tokio::time::sleep(Duration::from_millis(200)).await;
                    continue;
                }
                S::AwaitingInference { .. } if chat.has_steer() => P::Steered,
                S::AwaitingInference { .. } => {
                    let body = Self::request(&chat, rules, executor).await?;
                    self.progress(id, expected, P::Requested(body.clone()))?;
                    expected = None;
                    let mut last_check = std::time::Instant::now();
                    let response = OllamaChatRequest {
                        server: OllamaServerUrl::local()?,
                        model: body.model,
                        messages: body.messages,
                        tools: body.tools,
                        options: body.options,
                    }
                    .receive(executor, |_| {
                        executor.cancellation().bail_if_cancelled()?;
                        if last_check.elapsed() < Duration::from_millis(200) {
                            return Ok(());
                        }
                        last_check = std::time::Instant::now();
                        ensure!(
                            matches!(self.snapshot(id)?.status.state, S::Inferring),
                            "Inference cancelled"
                        );
                        Ok(())
                    })
                    .await;
                    match response {
                        Ok(r) => P::Generated {
                            measurement: Some(ChatMeasurement::capture(&r, executor).await),
                            ids: r
                                .message
                                .tool_calls
                                .iter()
                                .map(|_| ChatCallId::default())
                                .collect(),
                            assistant: ChatMessage::new(ExecutionOrigin::Agent, r.message),
                        },
                        Err(e) => P::Failed(format!("{e:#}")),
                    }
                }
                S::Inferring | S::Executing(_) => P::Interrupted,
                S::Proposed(cid) | S::Validated(cid) | S::Ready(cid) => {
                    let call = chat.call(cid)?;
                    let review = ChatReview::new(executor, rules, &chat, call)?;
                    match review.prepare(results).await {
                        Err(e) => P::Rejected(format!("Command could not be prepared: {e:#}")),
                        Ok((_, stages)) if matches!(chat.status.state, S::Proposed(_)) => {
                            P::Validated(stages.into_iter().map(Into::into).collect())
                        }
                        Ok((prepared, stages)) => match review.check(&stages) {
                            Err(e) => P::Rejected(format!("{e:#}")),
                            Ok(ask) if matches!(chat.status.state, S::Validated(_)) => {
                                P::Execution(if ask {
                                    ChatGate::Pending { revision: rev + 1 }
                                } else {
                                    ChatGate::Allowed
                                })
                            }
                            Ok(true) if call.execution != ChatGate::Approved => {
                                P::Rejected("Permission changed during review".into())
                            }
                            Ok(_) => {
                                self.progress(id, expected, P::Dispatched)?;
                                expected = None;
                                let (token, work) =
                                    executor.cancellable_child_scope(|child| async move {
                                        let mut review = review;
                                        review.executor = review
                                            .executor
                                            .with_cancellation_scope(child.cancellation().clone());
                                        review.execute(prepared, &stages, results).await
                                    });
                                tokio::pin!(work);
                                let result = loop {
                                    tokio::select! {
                                        result=&mut work=>break result,
                                        _=tokio::time::sleep(Duration::from_millis(200))=>{
                                            let current=self.snapshot(id)?;
                                            if !matches!(current.status.state,S::Executing(active) if active==cid) {
                                                token.request_cancel("Agent chat tool cancelled");
                                                let _=work.await;
                                                return Ok(current.status);
                                            }
                                        }
                                    }
                                };
                                match result {
                                    Ok((value, Some(max_share_tokens))) => P::Limited {
                                        outcome: ChatOutcome::Succeeded(value),
                                        max_share_tokens,
                                    },
                                    Ok((value, None)) => P::Finished(ChatOutcome::Succeeded(value)),
                                    Err(e) => P::Finished(ChatOutcome::Failed(format!("{e:#}"))),
                                }
                            }
                        },
                    }
                }
                S::ReviewingOutput(cid) => {
                    let policy = rules.load()?.rule(&Target::ToolResult);
                    let sharing = match (&chat.call(cid)?.review, policy) {
                        (_, Rule::Deny) => Rule::Deny,
                        (Some(ChatReviewChoice::Run { deferred, .. }), _)
                            if !deferred.is_empty() =>
                        {
                            Rule::Ask
                        }
                        (Some(ChatReviewChoice::Run { sharing, .. }), _) => *sharing,
                        _ => policy,
                    };
                    P::Disclosure(match sharing {
                        Rule::Ask => ChatGate::Pending { revision: rev + 1 },
                        Rule::Allow => ChatGate::Allowed,
                        Rule::Deny => ChatGate::Denied,
                    })
                }
                S::Replying(cid) => {
                    let c = chat.call(cid)?;
                    let policy = rules.load()?;
                    let allowed = c.disclosure != ChatGate::Denied
                        && policy.rule(&Target::ToolResult) != Rule::Deny;
                    let cap = chat
                        .usage_with_policy(None, &policy)?
                        .effective_share_tokens
                        .min(c.max_share_tokens.unwrap_or(u64::MAX));
                    P::Replied(c.reply(c.model_text(results, cap, allowed)?))
                }
            };
            let next = self.progress(id, expected, change)?;
            if one
                || matches!(
                    next.status.state,
                    S::Failed(_) | S::Interrupted | S::Cancelled
                )
            {
                return Ok(next.status);
            }
        }
    }
}

impl ChatToolCall {
    /// Only policy-authorized output can advertise a handle. A budget notice
    /// carries metadata only, even if the payload allowance has reached zero.
    pub(super) fn model_text(
        &self,
        results: &ShellToolResults,
        cap: u64,
        allowed: bool,
    ) -> Result<String> {
        if !allowed {
            return Ok(match &self.review {
                Some(ChatReviewChoice::Deny {
                    reason: Some(reason),
                    ..
                }) if self.disclosure == ChatGate::Denied => format!("Output withheld: {reason}"),
                _ => "Output withheld by policy".into(),
            });
        }
        let text = self
            .local_text()
            .ok_or_else(|| eyre!("Missing result for {}", self.id))?;
        let tokens = (text.len() as u64).div_ceil(4);
        if tokens <= cap {
            return Ok(text.to_owned());
        }
        let mut notice = format!(
            "Output withheld (about {tokens} tokens, {} bytes, allowance {cap} tokens).",
            text.len()
        );
        let Some((index, output)) = results.for_call(self.id)? else {
            notice.push_str(" Typed result unavailable in this session.");
            return Ok(notice);
        };
        let prefix = format!("tool-result show {index}");
        if let Some(shape) = crate::ShellPipelineShape::from_output(&output) {
            notice.push_str(&format!(" Inspect: `{prefix} | shape`."));
            if output
                .peek_facet()
                .is_some_and(|v| v.innermost_peek().as_str().is_some())
            {
                notice.push_str(&format!(
                    " Sample: `{prefix} | substring --start 0 --length 100`."
                ));
            } else if shape.materialized_rows().is_some() {
                notice.push_str(&format!(" Sample: `{prefix} | limit 3 | as json`."));
            }
        } else {
            notice.push_str(" No typed shape available.");
        }
        Ok(notice)
    }
}
