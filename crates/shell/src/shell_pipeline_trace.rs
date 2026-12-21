use crate::ShellPipelineStep;
use cloud_terrastodon_app::CliOutput;
use std::cell::RefCell;

tokio::task_local! {
    static TRACE: RefCell<ShellPipelineTrace>;
    static INPUT_ROWS: RefCell<Option<Vec<usize>>>;
}

/// Local, opt-in inspection of the steps actually executed by one shell invocation.
/// Values share their existing renderers, and are never serialized into notebook history.
#[derive(Default, Debug)]
pub struct ShellPipelineTrace {
    pub steps: Vec<ShellPipelineStep>,
    pub truncated: bool,
}

impl ShellPipelineTrace {
    // Keep even a generated pipeline from retaining an unbounded number of outputs.
    const MAX_STEPS: usize = 64;

    /// Observe a single invocation, including completed steps before a later failure.
    pub async fn capture<T>(invocation: impl Future<Output = T>) -> (T, Self) {
        TRACE
            .scope(RefCell::default(), async {
                let result = invocation.await;
                (result, TRACE.with(RefCell::take))
            })
            .await
    }

    /// Keep row indices local to a single invocation. Nested row programs
    /// and rule evaluation must never supply edges for an unrelated stage.
    pub(crate) async fn capture_rows<T>(
        invocation: impl Future<Output = T>,
    ) -> (T, Option<Vec<usize>>) {
        INPUT_ROWS
            .scope(RefCell::default(), async {
                let result = invocation.await;
                (result, INPUT_ROWS.with(RefCell::take))
            })
            .await
    }

    pub(crate) fn track_rows(len: usize) -> bool {
        // Bound auxiliary memory and the number of connectors drawn per stage.
        len <= 2048 && INPUT_ROWS.try_with(|_| ()).is_ok() && !crate::shell_stream::inside_row()
    }

    pub(crate) fn set_input_rows(indices: Vec<usize>) {
        INPUT_ROWS.with(|rows| *rows.borrow_mut() = Some(indices));
    }

    pub(crate) fn record(
        command: &str,
        input_from: Option<usize>,
        output: &CliOutput,
        input_rows: Option<Vec<usize>>,
    ) -> Option<usize> {
        TRACE
            .try_with(|trace| {
                if crate::shell_stream::inside_row() {
                    return None;
                }
                let mut trace = trace.borrow_mut();
                let hidden = output.provenance().has_hidden_content();
                if hidden {
                    // An explicit hide can redact a value produced several steps back.
                    for step in &mut trace.steps {
                        step.output = None;
                        step.input_rows = None;
                    }
                }
                if trace.steps.len() >= Self::MAX_STEPS {
                    trace.truncated = true;
                    return None;
                }
                let index = trace.steps.len();
                let value = (!hidden
                    && output.live_handle().is_none()
                    && !output.is_failure()
                    && output.has_value())
                .then(|| output.clone_value());
                trace.steps.push(ShellPipelineStep {
                    command: command.to_owned(),
                    input_from,
                    input_rows: input_rows.filter(|_| value.is_some()),
                    output: value,
                });
                Some(index)
            })
            .ok()
            .flatten()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::CloudTerrastodonShellExpression;
    use crate::ShellVariables;
    use crate::shell_list_view::ShellListView;
    use cloud_terrastodon_cache::WorkCache;
    use cloud_terrastodon_execution::AnonymousAuthenticationProvider;
    use cloud_terrastodon_execution::CloudTerrastodonExecutor;
    use eyre::Result;
    use std::sync::Arc;
    use teamy_cancellation::CancellationToken;

    #[tokio::test]
    async fn pipeline_trace_redacts_earlier_outputs_even_when_the_hide_step_overflows() {
        use cloud_terrastodon_execution::DisclosurePolicy;
        let (_, trace) = ShellPipelineTrace::capture(async {
            let value = CliOutput::facet(123);
            for _ in 0..ShellPipelineTrace::MAX_STEPS {
                ShellPipelineTrace::record("value", None, &value, None);
            }
            let hidden = value.with_disclosure(DisclosurePolicy::Hidden);
            ShellPipelineTrace::record("hide", None, &hidden, None);
        })
        .await;
        assert!(trace.truncated);
        assert_eq!(trace.steps.len(), ShellPipelineTrace::MAX_STEPS);
        assert!(trace.steps.iter().all(|step| step.output.is_none()));
    }

    #[tokio::test]
    async fn pipeline_trace_preserves_results_and_statement_boundaries() -> Result<()> {
        CancellationToken::new()
            .with_async_scope(async |scope| {
                let executor = CloudTerrastodonExecutor::new(
                    WorkCache::temporary()?,
                    Arc::new(AnonymousAuthenticationProvider),
                    scope,
                );
                let variables = ShellVariables::default();
                let run = async |source: &str| {
                    let prepared = source
                        .parse::<CloudTerrastodonShellExpression>()?
                        .prepare_notebook(&executor)
                        .await?;
                    eyre::Ok(
                        ShellPipelineTrace::capture(
                            prepared.invoke_with_variables(&executor, &variables),
                        )
                        .await,
                    )
                };
                let (result, trace) = run("echo hi; [1,2,3] | where { $_ > 1 } | count").await?;
                assert_eq!(trace.steps.len(), 4);
                assert_eq!(trace.steps[1].input_from, None);
                assert_eq!(trace.steps[2].input_from, Some(1));
                assert_eq!(trace.steps[3].input_from, Some(2));
                assert_eq!(trace.steps[2].input_rows.as_deref(), Some(&[1, 2][..]));
                for (step, expected) in trace.steps[1..3].iter().zip([3, 2]) {
                    let value = step.output.as_ref().unwrap().peek_facet_rows().unwrap();
                    assert_eq!(ShellListView::new(value).unwrap().len(), expected);
                }
                let result = result?;
                assert_eq!(
                    result.peek_facet().unwrap().shape(),
                    trace.steps[3]
                        .output
                        .as_ref()
                        .unwrap()
                        .peek_facet()
                        .unwrap()
                        .shape()
                );
                let (result, trace) = run("echo invalid | from json").await?;
                assert!(result.is_err());
                assert_eq!(
                    trace.steps[0]
                        .output
                        .as_ref()
                        .unwrap()
                        .peek_facet()
                        .unwrap()
                        .as_str(),
                    Some("invalid")
                );
                let (result, trace) =
                    run("[4,1,4,1] | where { $_ > 2 } | select { $_ + 1 }").await?;
                result?;
                assert_eq!(trace.steps[1].input_rows.as_deref(), Some(&[0, 2][..]));
                assert_eq!(trace.steps[2].input_rows.as_deref(), Some(&[0, 1][..]));
                let (result, trace) = run("[1,2] | select { echo hi } | count").await?;
                result?;
                assert_eq!(
                    trace.steps.len(),
                    3,
                    "row bodies must not become trace stages"
                );
                assert_eq!(trace.steps[1].input_rows.as_deref(), Some(&[0, 1][..]));
                let (_, trace) = run("[1,2] | where { $_ > 1 } | hide").await?;
                assert!(
                    trace
                        .steps
                        .iter()
                        .all(|step| step.input_rows.is_none() && step.output.is_none())
                );
                let (_, trace) = run("echo private | hide | from json").await?;
                assert!(!trace.steps.is_empty());
                assert!(trace.steps.iter().all(|step| step.output.is_none()));
                eyre::Ok(())
            })
            .await
    }
}
