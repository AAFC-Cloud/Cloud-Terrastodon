use super::NotebookCellApproval;
use cloud_terrastodon_execution::ExecutionFuture;
use cloud_terrastodon_execution::ExecutionOrigin;
use cloud_terrastodon_execution::OperationAuthorizationDecision;
use cloud_terrastodon_execution::OperationAuthorizationDecisionRequest;
use cloud_terrastodon_execution::OperationAuthorizationPolicy;
use cloud_terrastodon_shell::CommandProfilePolicy;
use eframe::egui::Context;
use eyre::ensure;
use eyre::eyre;
use tokio::sync::Mutex;
use tokio::sync::mpsc;
use tokio::sync::oneshot;

pub(super) type ApprovalPrompt = (NotebookCellApproval, oneshot::Sender<bool>);

/// Only installed on a manually launched notebook execution. An unapproved
/// invocation suspends in its own future, preserving the row and its cursor.
pub(super) struct NotebookAuthorizationPolicy {
    inner: CommandProfilePolicy,
    ctx: Context,
    prompts: mpsc::UnboundedSender<ApprovalPrompt>,
    review: Mutex<()>,
}

impl NotebookAuthorizationPolicy {
    pub fn new(
        inner: CommandProfilePolicy,
        ctx: Context,
        prompts: mpsc::UnboundedSender<ApprovalPrompt>,
    ) -> Self {
        Self {
            inner,
            ctx,
            prompts,
            review: Mutex::new(()),
        }
    }

    fn decide<'a>(
        &'a self,
        request: &'a OperationAuthorizationDecisionRequest,
        consume: bool,
    ) -> ExecutionFuture<'a, OperationAuthorizationDecision> {
        Box::pin(async move {
            let decide = || {
                if consume {
                    self.inner.evaluate(request)
                } else {
                    self.inner.inspect(request)
                }
            };
            let decision = decide().await?;
            if !matches!(decision, OperationAuthorizationDecision::Ask(_))
                || request.origin != ExecutionOrigin::User
            {
                return Ok(decision);
            }
            // Serialize only the approval prompts. A grant issued for an earlier
            // row may already cover the next waiter, so check again under the lock.
            let _guard = self.review.lock().await;
            let decision = decide().await?;
            let OperationAuthorizationDecision::Ask(ask) = decision else {
                return Ok(decision);
            };
            let (sender, receiver) = oneshot::channel();
            let prompt = NotebookCellApproval::runtime(
                request.clone(),
                ask.reason,
                self.inner.profile().force_ask,
            );
            self.prompts
                .send((prompt, sender))
                .map_err(|_| eyre!("No notebook available to review {}", request.operation))?;
            self.ctx.request_repaint();
            let approved = receiver
                .await
                .map_err(|_| eyre!("Notebook approval cancelled for {}", request.operation))?;
            ensure!(
                approved,
                "Notebook permission denied for {}",
                request.operation
            );
            decide().await
        })
    }
}

impl OperationAuthorizationPolicy for NotebookAuthorizationPolicy {
    fn inspect<'a>(
        &'a self,
        request: &'a OperationAuthorizationDecisionRequest,
    ) -> ExecutionFuture<'a, OperationAuthorizationDecision> {
        self.decide(request, false)
    }

    fn evaluate<'a>(
        &'a self,
        request: &'a OperationAuthorizationDecisionRequest,
    ) -> ExecutionFuture<'a, OperationAuthorizationDecision> {
        self.decide(request, true)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use cloud_terrastodon_execution::OperationAuthorizationDecisionLog;
    use cloud_terrastodon_execution::OperationAuthorizationScope;
    use cloud_terrastodon_execution::OperationAuthorizationScopeContext;
    use cloud_terrastodon_shell::CloudTerrastodonShellExpression;
    use cloud_terrastodon_shell::CommandProfile;
    use cloud_terrastodon_shell::ShellVariables;
    use eyre::Result;

    #[tokio::test]
    async fn eleventh_dispatch_waits_for_review_without_rerunning_earlier_rows() -> Result<()> {
        let context = OperationAuthorizationScopeContext::default()
            .with_notebook_id("workbook")
            .with_cell_id("cell")
            .with_new_cell_run("reviewed".into());
        let stage = "agent prompt set hello"
            .parse::<CloudTerrastodonShellExpression>()?
            .review_notebook_with_variables(&ShellVariables::default())?
            .unwrap()
            .remove(0);
        let request = stage.to_decision_request(ExecutionOrigin::User, context);
        let log = OperationAuthorizationDecisionLog::in_memory();
        let mut initial = NotebookCellApproval::runtime(request.clone(), None, false);
        let draft = &mut initial.stages[0].2.as_mut().unwrap().permit;
        draft.scope =
            OperationAuthorizationScope::cell(&request.scope_context, request.origin, false)?;
        draft.max_uses = Some(10);
        initial.record_grants(&log)?;
        let (sender, mut prompts) = mpsc::unbounded_channel();
        let policy = NotebookAuthorizationPolicy::new(
            CommandProfilePolicy::new(CommandProfile::strict_ask()?, Vec::new(), log.clone()),
            Context::default(),
            sender,
        );
        for _ in 0..10 {
            assert!(matches!(
                policy.inspect(&request).await?,
                OperationAuthorizationDecision::Permit(_)
            ));
            assert!(matches!(
                policy.evaluate(&request).await?,
                OperationAuthorizationDecision::Permit(_)
            ));
        }
        let review = async {
            let (prompt, reply) = prompts.recv().await.unwrap();
            assert_eq!(prompt.stages[0].0, request);
            prompt.record_grants(&log)?;
            reply.send(true).unwrap();
            eyre::Ok(())
        };
        tokio::time::timeout(std::time::Duration::from_secs(5), async {
            let (decision, result) = tokio::join!(policy.evaluate(&request), review);
            result?;
            assert!(matches!(
                decision?,
                OperationAuthorizationDecision::Permit(_)
            ));
            eyre::Ok(())
        })
        .await??;
        assert!(matches!(
            log.inspect_at(&request, jiff::Timestamp::now())?,
            OperationAuthorizationDecision::Ask(_)
        ));
        Ok(())
    }
}
