use crate::CallerPrincipal;
use crate::ResourceCapabilityGrant;
/// Check an authenticated review against authority supplied by the host.
pub fn validate_review_authority(
    reviewer: &CallerPrincipal,
    target_caller: &CallerPrincipal,
    requested_grants: &[ResourceCapabilityGrant],
    reviewer_delegatable_grants: &[ResourceCapabilityGrant],
) -> Result<(), String> {
    if matches!(reviewer, CallerPrincipal::Human) {
        return Ok(());
    }
    if matches!(reviewer, CallerPrincipal::AnonymousAgent) {
        return Err("Anonymous agents cannot approve reviews".into());
    }
    if reviewer == target_caller
        || (reviewer.chat_id().is_some() && reviewer.chat_id() == target_caller.chat_id())
    {
        return Err("Self-approval is forbidden".into());
    }
    for grant in requested_grants {
        if !reviewer_delegatable_grants.iter().any(|parent| {
            parent.delegatable
                && parent.kind == grant.kind
                && (parent.id.is_none() || parent.id == grant.id)
                && (parent.live_handle_id.is_none()
                    || parent.live_handle_id == grant.live_handle_id)
                && (parent.generation.is_none() || parent.generation == grant.generation)
                && grant
                    .allowed_rights
                    .iter()
                    .all(|right| parent.allowed_rights.contains(right))
        }) {
            return Err(format!("No delegatable authority for {:?}", grant.kind));
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::validate_review_authority;
    use crate::CallerPrincipal;
    use crate::ExecutionOrigin;
    use crate::ResourceCapabilityGrant;
    use crate::ResourceCapabilityRight;
    use crate::ResourceKind;

    #[test]
    fn blocks_anonymous_and_same_chat_notebook_self_approval() {
        let agent = CallerPrincipal::AgentChat {
            chat_id: "chat-1".into(),
        };
        let launched_cell = CallerPrincipal::NotebookCell {
            notebook_id: "nb-1".into(),
            cell_id: "cell-1".into(),
            origin: ExecutionOrigin::Agent,
            chat_id: Some("chat-1".into()),
        };
        assert!(validate_review_authority(&agent, &launched_cell, &[], &[]).is_err());
        let user_cell = CallerPrincipal::NotebookCell {
            notebook_id: "nb".into(),
            cell_id: "cell".into(),
            origin: ExecutionOrigin::User,
            chat_id: Some("chat-1".into()),
        };
        assert!(validate_review_authority(&user_cell, &agent, &[], &[]).is_err());
        assert!(
            validate_review_authority(&CallerPrincipal::AnonymousAgent, &agent, &[], &[]).is_err()
        );

        let supervisor = CallerPrincipal::AgentChat {
            chat_id: "supervisor".into(),
        };
        let parent = ResourceCapabilityGrant {
            kind: ResourceKind::LiveFileHandle,
            id: Some("file-a".into()),
            allowed_rights: vec![ResourceCapabilityRight::Read],
            live_handle_id: None,
            generation: None,
            delegatable: true,
        };
        let child_ok = ResourceCapabilityGrant {
            delegatable: false,
            ..parent.clone()
        };
        let child_escalated = ResourceCapabilityGrant {
            id: None,
            ..child_ok.clone()
        };
        assert!(
            validate_review_authority(
                &supervisor,
                &agent,
                &[child_ok],
                std::slice::from_ref(&parent)
            )
            .is_ok()
        );
        assert!(
            validate_review_authority(&supervisor, &agent, &[child_escalated], &[parent]).is_err()
        );
    }
}
