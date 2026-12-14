use super::*;
use cloud_terrastodon_execution::ExecutionOrigin::{Agent, User};
use cloud_terrastodon_ollama_types::*;
use eyre::Result;

#[test]
fn durable_review_replays_only_complete_batches_and_rejects_stale_or_agent_decisions() -> Result<()>
{
    use ChatProgress as P;
    let dir = tempfile::tempdir()?;
    let store = ChatStore::new(dir.path().into());
    let id = store
        .create("local".parse()?, "Chat".into(), String::new(), User)?
        .chat_id;
    let owner = store.claim(id)?;
    assert!(store.claim(id).is_err());
    assert!(store.try_claim(id)?.is_none());
    let user = ChatMessage::new(User, OllamaMessage::new(OllamaMessageRole::User, "test"));
    store.append(
        id,
        None,
        User,
        ChatChange::Enqueued(QueuedMessage {
            delivery: ChatDelivery::Queue,
            message: user.clone(),
        }),
    )?;
    store.append(id, None, User, ChatChange::Delivered(user.id))?;
    let advance = |p| store.append(id, None, Agent, ChatChange::Progress(p));
    advance(P::Requested(OllamaChatBody {
        model: "local".parse()?,
        messages: vec![user.message],
        tools: vec![],
        stream: true,
        options: None,
    }))?;
    let mut assistant = OllamaMessage::new(OllamaMessageRole::Assistant, "");
    let ids: Vec<_> = (0..3).map(|_| ChatCallId::default()).collect();
    for i in 0..3 {
        let mut call: OllamaToolCall = facet_json::from_str(
            r#"{"function":{"name":"shell_execute","arguments":{"command":"help list --short"}}}"#,
        )?;
        call.id = Some(format!("tool-{i}"));
        assistant.tool_calls.push(call);
    }
    advance(P::Generated {
        measurement: None,
        assistant: ChatMessage::new(Agent, assistant),
        ids: ids.clone(),
    })?;
    let replacement = P::Replaced {
        call: ids[0],
        expression: "help select".into(),
    };
    let changed = advance(replacement.clone())?;
    assert_eq!(changed.call(ids[0])?.expression()?, "help select");
    assert_eq!(
        changed.batch.unwrap().message.tool_calls[0],
        changed.calls[0].proposal
    );
    let rev = advance(P::Validated(vec![]))?.status.revision + 1;
    assert!(advance(replacement).is_err());
    advance(P::Execution(ChatGate::Pending { revision: rev }))?;
    drop(owner);
    let reopened = ChatStore::new(dir.path().into());
    let _new_owner = reopened.claim(id)?;
    let decide = |revision| P::Decision {
        call: ids[0],
        revision,
        allow: true,
    };
    assert!(advance(decide(rev)).is_err());
    assert!(
        reopened
            .append(id, None, User, ChatChange::Progress(decide(rev + 1)))
            .is_err()
    );
    let run = ChatReviewChoice::Run {
        sharing: crate::AgentApprovalRule::Ask,
        deferred: vec![],
        granted: vec![],
    };
    assert!(
        advance(P::Review {
            call: ids[0],
            revision: rev,
            choice: run.clone()
        })
        .is_err()
    );
    for (call, revision, choice) in [
        (ids[0], rev + 1, run.clone()),
        (ids[1], rev, run.clone()),
        (ids[0], rev, ChatReviewChoice::Share),
    ] {
        assert!(
            reopened
                .submit_review(id, call, revision, choice, || panic!(
                    "stale or invalid click saved a permit"
                ))
                .is_err()
        );
    }
    let mut grants = 0;
    reopened.submit_review(id, ids[0], rev, run.clone(), || {
        grants += 1;
        Ok(())
    })?;
    assert!(
        reopened
            .submit_review(id, ids[0], rev, run, || panic!("duplicate grant"))
            .is_err()
    );
    assert_eq!(grants, 1);
    assert!(matches!(
        store.snapshot(id)?.calls[0].review,
        Some(ChatReviewChoice::Run {
            sharing: crate::AgentApprovalRule::Ask,
            ..
        })
    ));
    assert!(advance(decide(rev)).is_err());
    let mut interrupted = advance(P::Dispatched)?;
    let mut event = store.history(id)?.pop().unwrap();
    event.revision += 1;
    event.change = ChatChange::Progress(P::Interrupted);
    interrupted.advance(&P::Interrupted, &event)?;
    assert!(matches!(interrupted.status.state, ChatState::Interrupted));
    assert!(matches!(
        interrupted.calls[0].outcome,
        ChatOutcome::Interrupted
    ));
    assert!(interrupted.advance(&P::Dispatched, &event).is_err());
    assert!(
        interrupted
            .advance(&P::Finished(ChatOutcome::Succeeded("late".into())), &event)
            .is_err()
    );
    assert!(advance(P::Dispatched).is_err());
    advance(P::Finished(ChatOutcome::Succeeded("private".to_owned())))?;
    let disclosure = rev + 4;
    advance(P::Disclosure(ChatGate::Pending {
        revision: disclosure,
    }))?;
    let snapshot = store.append(
        id,
        None,
        User,
        ChatChange::Progress(P::Decision {
            call: ids[0],
            revision: disclosure,
            allow: false,
        }),
    )?;
    let reply = snapshot.calls[0].reply("withheld");
    let mut incomplete = advance(P::Replied(reply))?;
    assert_eq!(incomplete.messages.len(), 1);
    let complete = advance(incomplete.supersede()?)?;
    assert_eq!(complete.messages.len(), 5);
    assert_eq!(complete.messages[2].message.content, "withheld");
    assert!(
        matches!(&complete.clone().visible_to(Agent).calls[0].outcome, ChatOutcome::Succeeded(s) if s == "withheld")
    );
    assert!(
        matches!(&complete.clone().visible_to(User).calls[0].outcome, ChatOutcome::Succeeded(s) if s == "private")
    );
    assert!(
        complete.calls[1..]
            .iter()
            .all(|c| matches!(c.outcome, ChatOutcome::Superseded))
    );
    assert_eq!(
        store
            .history(id)?
            .iter()
            .filter(|e| matches!(e.change, ChatChange::Progress(P::Dispatched)))
            .count(),
        1
    );
    assert_eq!(store.at(id, Some(rev))?.messages.len(), 1);
    assert!(matches!(
        complete.status.state,
        ChatState::AwaitingInference { .. }
    ));
    Ok(())
}
