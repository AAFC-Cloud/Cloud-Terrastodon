use cloud_terrastodon_azure_cli::AzureShellIdentity;
use cloud_terrastodon_shell::AgentApprovalRule;
use cloud_terrastodon_shell::AgentShellStageEvaluation;
use eyre::Result;
use eyre::eyre;
use std::sync::Arc;
use std::sync::Mutex;
use std::sync::MutexGuard;

/// Read access chosen by the user for one conversation and shared with its turns.
#[derive(Clone, Default)]
pub(super) struct AgentChatReadGrants(Arc<Mutex<Vec<AzureShellIdentity>>>);

impl AgentChatReadGrants {
    pub(super) fn list(&self) -> Result<Vec<AzureShellIdentity>> {
        Ok(self.grants()?.clone())
    }

    pub(super) fn grant(&self, scopes: Vec<AzureShellIdentity>) -> Result<()> {
        let mut grants = self.grants()?;
        for scope in scopes {
            if !grants.contains(&scope) {
                grants.push(scope);
            }
        }
        Ok(())
    }

    pub(super) fn revoke(&self, scope: &AzureShellIdentity) -> Result<()> {
        self.grants()?.retain(|grant| grant != scope);
        Ok(())
    }

    pub(super) fn apply(
        &self,
        stages: &mut [AgentShellStageEvaluation],
        force_approval: bool,
    ) -> Result<()> {
        if force_approval {
            return Ok(());
        }
        let grants = self.grants()?;
        for stage in stages.iter_mut().filter(|stage| {
            stage.stage.will_execute && stage.evaluation.effective_rule == AgentApprovalRule::Ask
        }) {
            if stage
                .stage
                .read_scope()?
                .is_some_and(|scope| grants.contains(scope))
            {
                stage.evaluation.effective_rule = AgentApprovalRule::Allow;
            }
        }
        Ok(())
    }

    fn grants(&self) -> Result<MutexGuard<'_, Vec<AzureShellIdentity>>> {
        self.0
            .lock()
            .map_err(|_| eyre!("the thread's read grants are unavailable"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use cloud_terrastodon_auth_types::AzureBearerAuthSource;
    use cloud_terrastodon_auth_types::AzureBearerAuthenticationSelection;
    use cloud_terrastodon_auth_types::AzureDevOpsAuthSelection;
    use cloud_terrastodon_shell::AgentApprovalPolicy;
    use cloud_terrastodon_shell::CloudTerrastodonShellExpression;

    #[test]
    fn grants_follow_resolved_scope_and_never_override_a_deny_or_forced_review() -> Result<()> {
        let selection = AzureBearerAuthenticationSelection {
            account_id: "00000000-0000-0000-0000-000000000001".parse()?,
            tenant_id: "00000000-0000-0000-0000-000000000002".parse()?,
            auth_source: AzureBearerAuthSource::Browser,
        };
        let azure = AzureShellIdentity::Azure(selection);
        let devops = AzureShellIdentity::AzureDevOps {
            organization: "example-a".parse()?,
            authentication: AzureDevOpsAuthSelection::Bearer(selection),
        };
        let grants = AgentChatReadGrants::default();
        let turn = grants.clone();
        grants.grant(vec![azure.clone(), devops.clone()])?;
        let other_thread = AgentChatReadGrants::default();

        let evaluate = |command: &str, identity, rule, force| {
            let expression: CloudTerrastodonShellExpression = command.parse()?;
            let mut stage = expression
                .approval_evaluations(&AgentApprovalPolicy::default())?
                .remove(0);
            stage.stage.resolved_identity = Some(identity);
            stage.evaluation.effective_rule = rule;
            eyre::Ok(move |grants: &AgentChatReadGrants| {
                let mut stage = stage.clone();
                grants.apply(std::slice::from_mut(&mut stage), force)?;
                eyre::Ok(stage.evaluation.effective_rule)
            })
        };
        const RESOURCE_GROUPS: &str = "az resource-group list --account personal --tenant example";
        const MEMBERS: &str = "az ad group member list --group-id 00000000-0000-0000-0000-000000000003 --account personal --tenant example";
        const WORK_ITEM: &str = "az dev-ops work-item show --org example-a --project Sample 42";
        let read_groups = evaluate(
            RESOURCE_GROUPS,
            azure.clone(),
            AgentApprovalRule::Ask,
            false,
        )?;
        assert_eq!(read_groups(&turn)?, AgentApprovalRule::Allow);
        assert_eq!(read_groups(&other_thread)?, AgentApprovalRule::Ask);
        let read_members = evaluate(MEMBERS, azure.clone(), AgentApprovalRule::Ask, false)?;
        assert_eq!(read_members(&turn)?, AgentApprovalRule::Allow);
        assert_eq!(
            evaluate(
                RESOURCE_GROUPS,
                azure.clone(),
                AgentApprovalRule::Deny,
                false
            )?(&turn)?,
            AgentApprovalRule::Deny
        );
        assert_eq!(
            evaluate(RESOURCE_GROUPS, azure.clone(), AgentApprovalRule::Ask, true)?(&turn)?,
            AgentApprovalRule::Ask
        );
        assert_eq!(
            evaluate(
                "agent prompt set 'change'",
                azure.clone(),
                AgentApprovalRule::Ask,
                false
            )?(&turn)?,
            AgentApprovalRule::Ask
        );

        let different_tenant = AzureShellIdentity::Azure(AzureBearerAuthenticationSelection {
            tenant_id: "00000000-0000-0000-0000-000000000004".parse()?,
            ..selection
        });
        assert_eq!(
            evaluate(
                RESOURCE_GROUPS,
                different_tenant,
                AgentApprovalRule::Ask,
                false
            )?(&turn)?,
            AgentApprovalRule::Ask
        );
        let different_org = AzureShellIdentity::AzureDevOps {
            organization: "example-b".parse()?,
            authentication: AzureDevOpsAuthSelection::Bearer(selection),
        };
        assert_eq!(
            evaluate(WORK_ITEM, different_org, AgentApprovalRule::Ask, false)?(&turn)?,
            AgentApprovalRule::Ask
        );
        assert_eq!(
            evaluate(WORK_ITEM, devops, AgentApprovalRule::Ask, false)?(&turn)?,
            AgentApprovalRule::Allow
        );

        grants.revoke(&azure)?;
        assert_eq!(read_groups(&turn)?, AgentApprovalRule::Ask);
        Ok(())
    }
}
