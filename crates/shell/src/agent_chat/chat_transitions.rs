use super::*;
use crate::AgentApprovalRule;
use cloud_terrastodon_execution::ExecutionOrigin;
use cloud_terrastodon_ollama_types::OllamaMessageRole as Role;
use eyre::Result;
use eyre::bail;
use eyre::ensure;
use eyre::eyre;

impl ChatSnapshot {
    pub fn review_scope(
        &self,
        call: ChatCallId,
    ) -> cloud_terrastodon_execution::OperationAuthorizationScopeContext {
        let mut scope = cloud_terrastodon_execution::OperationAuthorizationScopeContext::default()
            .with_thread_id(self.status.chat_id.to_string());
        scope.tool_call_id = Some(call.to_string());
        scope.turn_id = self
            .calls
            .iter()
            .find(|c| c.id == call)
            .map_or(self.turn_started_at_revision, |c| {
                c.turn_started_at_revision
            })
            .map(|revision| format!("{}@{revision}", self.status.chat_id));
        scope
    }
    pub fn validate_context(messages: &[ChatMessage]) -> Result<()> {
        let mut pending = std::collections::VecDeque::new();
        let mut call_ids = std::collections::HashSet::new();
        let mut ids = std::collections::HashSet::new();
        for entry in messages {
            ensure!(ids.insert(entry.id), "Duplicate message");
            let msg = &entry.message;
            if msg.role == Role::Tool {
                let (id, name) = pending
                    .pop_front()
                    .ok_or_else(|| eyre!("Unpaired tool reply"))?;
                ensure!(
                    msg.tool_call_id == id && msg.tool_name.as_deref() == Some(name),
                    "Mismatched tool reply"
                );
            } else {
                ensure!(pending.is_empty(), "Missing tool reply");
                ensure!(
                    msg.tool_calls.is_empty() || msg.role == Role::Assistant,
                    "Only assistant messages can propose tools"
                );
                ensure!(
                    msg.tool_call_id.is_none(),
                    "Only tool messages may carry a tool call ID"
                );
                for call in &msg.tool_calls {
                    if let Some(id) = &call.id {
                        ensure!(
                            !id.is_empty() && call_ids.insert(id),
                            "Duplicate or empty tool call ID"
                        );
                    }
                }
                pending.extend(
                    msg.tool_calls
                        .iter()
                        .map(|c| (c.id.clone(), c.function.name.as_str())),
                );
            }
        }
        ensure!(pending.is_empty(), "Missing final tool reply");
        Ok(())
    }
    pub fn has_steer(&self) -> bool {
        self.queue.iter().any(|m| m.delivery == ChatDelivery::Steer)
    }
    pub fn call(&self, id: ChatCallId) -> Result<&ChatToolCall> {
        self.calls
            .iter()
            .find(|c| c.id == id)
            .ok_or_else(|| eyre!("Unknown {id}"))
    }
    /// A new profile invalidates outstanding prompts. Rebuild unexecuted
    /// proposals and re-evaluate disclosure without replaying any executed work.
    pub(super) fn profile_changed(&mut self) -> Result<()> {
        use ChatState as S;
        match self.status.state {
            S::AwaitingApproval { call: id, .. } | S::Validated(id) | S::Ready(id) => {
                let call = self.active_mut(id)?;
                call.execution = ChatGate::Unreviewed;
                call.outcome = ChatOutcome::Proposed;
                if call.binding.is_none() {
                    call.stages.clear();
                    call.review = None;
                }
                self.status.state = S::Proposed(id);
            }
            S::AwaitingDisclosure { call: id, .. } => {
                self.active_mut(id)?.disclosure = ChatGate::Unreviewed;
                self.status.state = S::ReviewingOutput(id);
            }
            _ => {}
        }
        Ok(())
    }

    fn active_mut(&mut self, id: ChatCallId) -> Result<&mut ChatToolCall> {
        self.calls
            .iter_mut()
            .find(|c| c.id == id && c.model_reply.is_none())
            .ok_or_else(|| eyre!("Inactive {id}"))
    }
    pub(super) fn advance(&mut self, p: &ChatProgress, event: &ChatEvent) -> Result<()> {
        use ChatGate as G;
        use ChatProgress as P;
        use ChatState as S;
        let rev = event.revision;
        let state = self.status.state.clone();
        self.status.state = match (state, p) {
            (S::Proposed(id), P::Replaced { call, expression }) if *call == id => {
                ensure!(
                    !expression.trim().is_empty(),
                    "Empty replacement expression"
                );
                let position = self
                    .calls
                    .iter()
                    .rev()
                    .position(|c| c.id == id)
                    .ok_or_else(|| eyre!("Unknown call {id}"))?;
                let record = self.active_mut(id)?;
                record.expression()?;
                record.proposal.function.arguments.insert(
                    "command".into(),
                    facet_json::from_str(&facet_json::to_string(expression)?)?,
                );
                record.expression()?;
                let proposal = record.proposal.clone();
                let slot = self
                    .batch
                    .as_mut()
                    .and_then(|b| b.message.tool_calls.iter_mut().rev().nth(position))
                    .ok_or_else(|| eyre!("Missing pending call"))?;
                *slot = proposal;
                S::Proposed(id)
            }
            (S::AwaitingInference { message_id }, P::Steered) if self.has_steer() => {
                self.queue.retain(|q| {
                    if q.delivery == ChatDelivery::Steer {
                        self.messages.push(q.message.clone());
                        false
                    } else {
                        true
                    }
                });
                S::AwaitingInference { message_id }
            }
            (S::AwaitingInference { .. }, P::Requested(_) | P::RequestMetadata { .. })
                if !self.has_steer() =>
            {
                self.request_revision = Some(rev);
                S::Inferring
            }
            (
                S::Inferring,
                P::Generated {
                    assistant,
                    ids,
                    measurement,
                },
            ) => {
                self.measurement = measurement.clone().unwrap_or_default();
                self.measurements
                    .insert(assistant.id, self.measurement.clone());
                ensure!(
                    event.schema_version < 5
                        || !ids.is_empty()
                        || !assistant.message.content.trim().is_empty(),
                    "Empty assistant reply"
                );
                ensure!(
                    assistant.message.role == Role::Assistant
                        && ids.len() == assistant.message.tool_calls.len(),
                    "Invalid assistant response"
                );
                for (proposal, id) in assistant.message.tool_calls.iter().zip(ids) {
                    ensure!(!self.calls.iter().any(|c| c.id == *id), "Duplicate call");
                    self.calls.push(ChatToolCall {
                        id: *id,
                        proposal: proposal.clone(),
                        turn_started_at_revision: self.turn_started_at_revision,
                        execution: G::Unreviewed,
                        disclosure: G::Unreviewed,
                        review: None,
                        stages: vec![],
                        binding: None,
                        dispatched_at: None,
                        execution_millis: 0,
                        outcome: ChatOutcome::Proposed,
                        max_share_tokens: None,
                        withheld_budget: None,
                        model_reply: None,
                    });
                }
                if let Some(id) = ids.first() {
                    self.batch = Some(assistant.clone());
                    S::Proposed(*id)
                } else {
                    self.messages.push(assistant.clone());
                    S::Idle
                }
            }
            (S::Inferring, P::Failed(reason)) => S::Failed(reason.clone()),
            (S::Proposed(id), P::Validated(stages) | P::Revalidated(stages)) => {
                ensure!(
                    self.call(id)?.binding.is_some() == matches!(p, P::Revalidated(_)),
                    "Expected a review matching the binding"
                );
                let c = self.active_mut(id)?;
                c.stages = stages.clone();
                c.outcome = ChatOutcome::Validated;
                S::Validated(id)
            }
            (S::Proposed(id) | S::Validated(id) | S::Ready(id), P::Rejected(reason)) => {
                let c = self.active_mut(id)?;
                c.outcome = ChatOutcome::Rejected(reason.clone());
                c.execution = G::Denied;
                S::ReviewingOutput(id)
            }
            (S::Ready(id), P::Revalidated(stages)) => {
                let call = self.active_mut(id)?;
                call.stages = stages.clone();
                call.execution = G::Unreviewed;
                S::Validated(id)
            }
            (S::Validated(id), P::Execution(gate)) => {
                self.active_mut(id)?.execution = gate.clone();
                match gate {
                    G::Pending { revision } if *revision == rev => S::AwaitingApproval {
                        call: id,
                        revision: rev,
                    },
                    G::Allowed => S::Ready(id),
                    G::Denied => {
                        let call = self.active_mut(id)?;
                        let reason = call
                            .stages
                            .iter()
                            .find(|s| s.review.evaluation.effective_rule == AgentApprovalRule::Deny)
                            .and_then(|s| s.review.evaluation.decision_reason.as_deref())
                            .filter(|s| !s.trim().is_empty())
                            .unwrap_or("Command execution was explicitly denied by a rule.");
                        call.outcome = ChatOutcome::Rejected(reason.to_owned());
                        S::ReviewingOutput(id)
                    }
                    _ => {
                        bail!("Invalid execution decision");
                    }
                }
            }
            (
                S::AwaitingApproval { call, revision },
                P::Decision {
                    call: c,
                    revision: r,
                    allow,
                },
            ) if event.actor == ExecutionOrigin::User && call == *c && revision == *r => {
                let record = self.active_mut(call)?;
                if *allow {
                    record.execution = G::Approved;
                    S::Ready(call)
                } else {
                    record.execution = G::Denied;
                    record.outcome = ChatOutcome::Rejected("Execution denied".into());
                    S::ReviewingOutput(call)
                }
            }
            (
                S::AwaitingApproval { call, revision } | S::AwaitingDisclosure { call, revision },
                P::Review {
                    call: c,
                    revision: r,
                    choice,
                    reviewer,
                },
            ) if call == *c
                && revision == *r
                && ((event.actor == ExecutionOrigin::User
                    && matches!(
                        reviewer,
                        None | Some(cloud_terrastodon_execution::CallerPrincipal::Human)
                    ))
                    || (event.actor == ExecutionOrigin::Agent
                        && matches!(self.status.state, S::AwaitingApproval { .. })
                        && matches!(
                            choice,
                            ChatReviewChoice::Deny { .. } | ChatReviewChoice::Run { .. }
                        )
                        && !matches!(
                            choice,
                            ChatReviewChoice::Run { granted, .. } if granted.is_empty()
                        )
                        && reviewer.as_ref().is_some_and(|supervisor| {
                            !matches!(
                                supervisor,
                                cloud_terrastodon_execution::CallerPrincipal::Human
                                    | cloud_terrastodon_execution::CallerPrincipal::AnonymousAgent
                            ) && supervisor.chat_id()
                                != Some(self.status.chat_id.to_string().as_str())
                        }))) =>
            {
                let execution = matches!(self.status.state, S::AwaitingApproval { .. });
                let record = self.active_mut(call)?;
                match choice {
                    ChatReviewChoice::Retry if execution => {
                        // A bound retry rechecks the concrete invocation. Retain
                        // the immutable checkpoint so the prefix cannot run again.
                        if record.binding.is_none() {
                            record.stages.clear();
                        }
                        record.execution = G::Unreviewed;
                        record.outcome = ChatOutcome::Proposed;
                        S::Proposed(call)
                    }
                    ChatReviewChoice::Run {
                        granted, deferred, ..
                    } if execution => {
                        ensure!(
                            deferred.iter().chain(granted).all(|&i| record
                                .stages
                                .get(i)
                                .is_some_and(|s| s.review.stage.will_execute)),
                            "Invalid review stage"
                        );
                        let mut decision = choice.clone();
                        if let (
                            Some(ChatReviewChoice::Run {
                                deferred: previous,
                                sharing: before,
                                ..
                            }),
                            ChatReviewChoice::Run {
                                deferred: combined,
                                sharing: after,
                                ..
                            },
                        ) = (&record.review, &mut decision)
                        {
                            for i in previous {
                                if !combined.contains(i) {
                                    combined.push(*i);
                                }
                            }
                            use crate::AgentApprovalRule::Ask;
                            use crate::AgentApprovalRule::Deny;
                            *after = match (*before, *after) {
                                (Deny, _) | (_, Deny) => Deny,
                                (Ask, _) | (_, Ask) => Ask,
                                _ => *after,
                            };
                        }
                        record.review = Some(decision);
                        record.execution = G::Approved;
                        S::Ready(call)
                    }
                    ChatReviewChoice::ShareDenialRule
                        if !execution && record.denial_rule().is_some() =>
                    {
                        record.review = Some(choice.clone());
                        record.disclosure = G::Approved;
                        S::Replying(call)
                    }
                    ChatReviewChoice::Share if !execution => {
                        record.disclosure = G::Approved;
                        S::Replying(call)
                    }
                    ChatReviewChoice::Deny { reason, stop } => {
                        record.review = Some(choice.clone());
                        if execution {
                            record.execution = G::Denied;
                            record.outcome = ChatOutcome::Rejected(
                                reason
                                    .clone()
                                    .filter(|s| !s.trim().is_empty())
                                    .unwrap_or_else(|| "Execution denied".into()),
                            );
                        } else {
                            record.disclosure = G::Denied;
                        }
                        if *stop {
                            return self.advance(&P::Cancelled, event);
                        }
                        if execution {
                            S::ReviewingOutput(call)
                        } else {
                            S::Replying(call)
                        }
                    }
                    _ => {
                        bail!("Decision does not match the pending review");
                    }
                }
            }
            (S::Executing(id), P::Bound(binding)) => {
                let call = self.active_mut(id)?;
                call.finish_interval(event.timestamp);
                let index = binding.index;
                ensure!(
                    call.binding.as_ref().is_none_or(|b| b.index < index),
                    "Pipeline cannot rewind"
                );
                let stage = call
                    .stages
                    .get_mut(index)
                    .ok_or_else(|| eyre!("Missing bound stage"))?;
                ensure!(
                    stage.review.stage.needs_pipeline_input
                        && stage.review.stage.command == binding.stage.review.stage.command
                        && !binding.stage.review.stage.needs_pipeline_input,
                    "Invalid pipeline binding"
                );
                *stage = binding.stage.clone();
                call.binding = Some((**binding).clone());
                call.outcome = ChatOutcome::Validated;
                match binding.stage.review.evaluation.effective_rule {
                    AgentApprovalRule::Allow if binding.stage.review.stage.is_call() => {
                        // No extra prompt. Revalidate the restored stage and dispatch
                        // under the current profile, without replaying its producer.
                        S::Ready(id)
                    }
                    AgentApprovalRule::Deny if binding.stage.review.stage.is_call() => {
                        call.execution = G::Denied;
                        let reason = binding
                            .stage
                            .review
                            .evaluation
                            .decision_reason
                            .as_deref()
                            .unwrap_or("No reason supplied");
                        call.outcome = ChatOutcome::Rejected(format!(
                            "Denied by command policy for {}. {reason}",
                            binding.stage.review.stage.command
                        ));
                        S::ReviewingOutput(id)
                    }
                    _ => {
                        call.execution = G::Pending { revision: rev };
                        S::AwaitingApproval {
                            call: id,
                            revision: rev,
                        }
                    }
                }
            }
            (S::Ready(id), P::Dispatched) => {
                let call = self.active_mut(id)?;
                call.dispatched_at = Some(event.timestamp);
                call.outcome = ChatOutcome::Running;
                S::Executing(id)
            }
            (
                S::Executing(id),
                P::Finished(outcome @ (ChatOutcome::Succeeded(_) | ChatOutcome::Failed(_)))
                | P::Limited {
                    outcome: outcome @ (ChatOutcome::Succeeded(_) | ChatOutcome::Failed(_)),
                    ..
                },
            ) => {
                let call = self.active_mut(id)?;
                call.finish_interval(event.timestamp);
                call.outcome = outcome.clone();
                if let P::Limited {
                    max_share_tokens, ..
                } = p
                {
                    call.max_share_tokens = Some(*max_share_tokens);
                }
                S::ReviewingOutput(id)
            }
            (S::Replying(id), P::Disclosure(G::Pending { revision }))
                if *revision == rev && self.active_mut(id)?.disclosure == G::Allowed =>
            {
                self.active_mut(id)?.disclosure = G::Pending { revision: rev };
                S::AwaitingDisclosure {
                    call: id,
                    revision: rev,
                }
            }
            (S::ReviewingOutput(id), P::Disclosure(gate)) => {
                self.active_mut(id)?.disclosure = gate.clone();
                match gate {
                    G::Pending { revision } if *revision == rev => S::AwaitingDisclosure {
                        call: id,
                        revision: rev,
                    },
                    G::Allowed | G::Denied => S::Replying(id),
                    _ => {
                        bail!("Invalid disclosure decision");
                    }
                }
            }
            (
                S::AwaitingDisclosure { call, revision },
                P::Decision {
                    call: c,
                    revision: r,
                    allow,
                },
            ) if event.actor == ExecutionOrigin::User && call == *c && revision == *r => {
                self.active_mut(call)?.disclosure = if *allow { G::Approved } else { G::Denied };
                S::Replying(call)
            }
            (S::Replying(id), P::Replied(reply) | P::WithheldForSize { reply, .. }) => {
                let call = self.active_mut(id)?;
                if let P::WithheldForSize {
                    allowance,
                    headroom,
                    ..
                } = p
                {
                    call.withheld_budget = Some((*allowance, *headroom));
                }
                call.model_reply = Some(reply.clone());
                self.publish_batch()?
            }
            (
                S::Proposed(_) | S::Validated(_) | S::AwaitingApproval { .. } | S::Ready(_),
                P::Superseded(replies),
            ) => {
                let calls = self.outstanding_mut()?;
                ensure!(calls.len() == replies.len(), "Missing supersession replies");
                for (call, reply) in calls.into_iter().zip(replies) {
                    call.outcome = ChatOutcome::Superseded;
                    call.model_reply = Some(reply.clone());
                }
                self.publish_batch()?
            }
            (state, P::Cancelled | P::Interrupted) if !state.terminal() => {
                if let Some(batch) = self.batch.take() {
                    for c in self
                        .calls
                        .iter_mut()
                        .rev()
                        .take(batch.message.tool_calls.len())
                    {
                        if matches!(c.outcome, ChatOutcome::Running) {
                            c.outcome = ChatOutcome::Interrupted;
                        } else if matches!(
                            c.outcome,
                            ChatOutcome::Proposed | ChatOutcome::Validated
                        ) {
                            c.outcome = ChatOutcome::Superseded;
                        }
                    }
                }
                self.replacement = None;
                if matches!(p, P::Cancelled) {
                    S::Cancelled
                } else {
                    S::Interrupted
                }
            }
            _ => {
                bail!("Invalid chat transition at revision {rev}");
            }
        };
        Ok(())
    }
    fn outstanding_mut(&mut self) -> Result<Vec<&mut ChatToolCall>> {
        let count = self
            .batch
            .as_ref()
            .ok_or_else(|| eyre!("Missing batch"))?
            .message
            .tool_calls
            .len();
        let start = self.calls.len() - count;
        Ok(self.calls[start..]
            .iter_mut()
            .filter(|c| c.model_reply.is_none())
            .collect())
    }
    pub fn supersede(&mut self) -> Result<ChatProgress> {
        Ok(ChatProgress::Superseded(
            self.outstanding_mut()?
                .into_iter()
                .map(|c| c.reply("Superseded before execution"))
                .collect(),
        ))
    }
    fn publish_batch(&mut self) -> Result<ChatState> {
        if let Some(next) = self.outstanding_mut()?.first() {
            return Ok(ChatState::Proposed(next.id));
        }
        let assistant = self.batch.take().ok_or_else(|| eyre!("Missing batch"))?;
        let count = assistant.message.tool_calls.len();
        let message_id = assistant.id;
        self.messages.push(assistant);
        self.messages.extend(
            self.calls[self.calls.len() - count..]
                .iter()
                .filter_map(|c| c.model_reply.clone()),
        );
        Self::validate_context(&self.messages)?;
        if let Some(messages) = self.replacement.take()
            && !self.has_steer()
        {
            self.messages = messages;
        }
        Ok(ChatState::AwaitingInference { message_id })
    }
}
