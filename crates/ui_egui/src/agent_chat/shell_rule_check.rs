use crate::background_load::launch_context;
use cloud_terrastodon_shell::ShellRuleExpression;
use eframe::egui::Context;
use eyre::Result;
use std::sync::Arc;
use std::sync::mpsc::Receiver;
use std::sync::mpsc::TryRecvError;

/// One static rule check for an editor input. Keep the validated expression
/// alive across repaints, since the shell's parsed branches follow its lifetime.
#[derive(Debug, Default)]
pub(super) enum ShellRuleCheck<Input> {
    #[default]
    Idle,
    Checking {
        input: Arc<Input>,
        job: Receiver<Result<ShellRuleExpression>>,
    },
    Checked {
        input: Arc<Input>,
        result: Result<ShellRuleExpression, Arc<str>>,
    },
}

impl<Input: Clone + Eq + Send + Sync + 'static> ShellRuleCheck<Input> {
    /// Only publish a result for the exact input currently displayed. Finish
    /// one check before starting another so typing can skip intermediate edits.
    pub fn poll(
        &mut self,
        ctx: &Context,
        current: &Input,
        check: impl FnOnce(&Input) -> Result<ShellRuleExpression> + Send + 'static,
    ) -> Option<Result<ShellRuleExpression, Arc<str>>> {
        if let Self::Checked { input, result } = self
            && input.as_ref() == current
        {
            return Some(result.clone());
        }
        if let Self::Checking { input, job } = self {
            let result = match job.try_recv() {
                Ok(result) => result,
                Err(TryRecvError::Empty) => return None,
                Err(TryRecvError::Disconnected) => Err(eyre::eyre!("Rule validation stopped")),
            };
            if input.as_ref() == current {
                let result = result.map_err(|error| Arc::<str>::from(format!("{error:#}")));
                *self = Self::Checked {
                    input: input.clone(),
                    result: result.clone(),
                };
                return Some(result);
            }
        }

        let input = Arc::new(current.clone());
        let source = input.clone();
        #[cfg(test)]
        STARTS.set(STARTS.get() + 1);
        *self = Self::Checking {
            input,
            job: launch_context(ctx, move || check(&source)),
        };
        None
    }
}

#[cfg(test)]
thread_local! {
    pub(super) static STARTS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}
