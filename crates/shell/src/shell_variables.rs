use crate::ShellVariableFrame;
use cloud_terrastodon_app::CliOutput;
use eyre::Result;
use eyre::ensure;
use std::collections::BTreeMap;

/// Named, typed values owned by the user's shell session.
#[derive(Clone)]
pub struct ShellVariables {
    frames: Vec<ShellVariableFrame>,
    next_temporary: u64,
    pub(crate) streams: crate::shell_stream::StreamIndex,
}

impl Default for ShellVariables {
    fn default() -> Self {
        Self {
            frames: vec![ShellVariableFrame::default()],
            next_temporary: 0,
            streams: Default::default(),
        }
    }
}
impl ShellVariables {
    pub fn depth(&self) -> usize {
        self.frames.len().saturating_sub(1)
    }
    pub fn push_scope(&mut self) -> usize {
        self.frames.push(ShellVariableFrame::default());
        self.depth()
    }
    pub fn pop_scope(&mut self) -> Result<()> {
        ensure!(self.frames.len() > 1, "cannot pop root variable scope");
        self.frames.pop();
        Ok(())
    }
    pub fn pop_to_depth(&mut self, target_depth: usize) {
        while self.depth() > target_depth {
            self.frames.pop();
        }
    }
    fn top(&mut self) -> &mut ShellVariableFrame {
        let depth = self.depth();
        &mut self.frames[depth]
    }
    pub(crate) fn row_scope(&self) -> Self {
        let mut child = self.clone();
        child.push_scope();
        child
    }

    /// Release unrelated stream owners from the per-invocation workspace copy.
    /// The plan is already prepared, so assignment targets can be distinguished
    /// from sources, including reads of the previous value on the right hand side.
    pub fn retain_stream_inputs(&mut self, plan: &crate::CloudTerrastodonPreparedShellExpression) {
        fn reads(plan: &crate::CloudTerrastodonPreparedShellExpression, name: &str) -> bool {
            use crate::ShellCommand;
            use crate::shell_execution_plan::ShellExecutionPlan;
            use crate::variable_command::VariableSubcommand;
            let ShellExecutionPlan::Pipeline {
                commands,
                following,
                ..
            } = &plan.execution
            else {
                return false;
            };
            // A nested 'var show' or 'set-diff' can receive a variable name from
            // row data, so keep its snapshot even when the name is dynamic.
            let nested = |text: &str| {
                text.contains("var")
                    || text.contains("set-diff")
                    || text.contains(&format!("${name}"))
            };
            commands
                .iter()
                .any(|command| match command.shell_command() {
                    Some(ShellCommand::Variable(args)) => match &args.command {
                        VariableSubcommand::Show(show) => show.name.trim() == name,
                        VariableSubcommand::Unset(unset) => unset.name.trim() == name,
                        VariableSubcommand::Set(_) => false,
                    },
                    Some(ShellCommand::SetDiff(args)) => args.against == name,
                    Some(ShellCommand::Map(args)) => {
                        args.selection.each.as_deref().is_some_and(nested)
                    }
                    Some(ShellCommand::Select(args)) => args.each.as_deref().is_some_and(nested),
                    Some(ShellCommand::Where(args)) => {
                        args.expression.iter().any(|expr| nested(expr))
                    }
                    Some(ShellCommand::Extend(args)) => args.fields.iter().any(|expr| nested(expr)),
                    Some(ShellCommand::ForEach(args)) => nested(&args.expression),
                    Some(ShellCommand::If(_) | ShellCommand::Notebook(_)) => true,
                    _ => false,
                })
                || following.iter().any(|stmt| reads(stmt, name))
        }
        for frame in &mut self.frames {
            frame.values.retain(|name, value| {
                crate::shell_stream::handle(value).is_none() || reads(plan, name)
            });
        }
    }

    pub fn iter(&self) -> impl Iterator<Item = (&str, &CliOutput)> {
        self.frames
            .iter()
            .flat_map(|f| f.values.iter().map(|(k, v)| (k.as_str(), v)))
            .collect::<BTreeMap<_, _>>()
            .into_iter()
    }

    pub fn get(&self, name: &str) -> Option<&CliOutput> {
        self.frames
            .iter()
            .rev()
            .find_map(|f| f.values.get(name.trim()))
    }

    pub(crate) fn validate_name(name: &str) -> Result<&str> {
        let name = name.trim();
        ensure!(!name.is_empty(), "Variable names cannot be blank");
        Ok(name)
    }

    /// Assign or replace one workspace binding while preserving its typed value.
    pub fn set(&mut self, name: &str, value: CliOutput) -> Result<()> {
        let name = Self::validate_name(name)?;
        self.top().values.insert(name.to_owned(), value);
        Ok(())
    }

    pub fn store(&mut self, value: CliOutput) -> String {
        loop {
            self.next_temporary += 1;
            let name = format!("temp{}", self.next_temporary);
            if self.get(&name).is_none() {
                self.top().values.insert(name.clone(), value);
                return name;
            }
        }
    }

    pub fn rename(&mut self, old_name: &str, name: &str) -> Result<()> {
        let name = Self::validate_name(name)?;
        if old_name == name {
            return Ok(());
        }
        ensure!(
            self.get(name).is_none(),
            "A variable named {name:?} already exists"
        );
        let Some(value) = self
            .frames
            .iter_mut()
            .rev()
            .find_map(|f| f.values.remove(old_name.trim()))
        else {
            eyre::bail!("Variable {old_name:?} does not exist");
        };
        self.top().values.insert(name.to_owned(), value);
        Ok(())
    }

    pub fn unset(&mut self, name: &str) -> bool {
        self.top().values.remove(name.trim()).is_some()
    }

    pub fn remove(&mut self, name: &str) {
        self.frames
            .iter_mut()
            .rev()
            .find_map(|f| f.values.remove(name.trim()));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn stream_cell_rerun_keeps_only_input_handles() -> Result<()> {
        use crate::CloudTerrastodonShellExpression;
        use crate::shell_stream::ShellStream;
        use crate::shell_stream_handle::ShellStreamHandle;
        use cloud_terrastodon_cache::WorkCache;
        use cloud_terrastodon_execution::AnonymousAuthenticationProvider;
        use cloud_terrastodon_execution::CloudTerrastodonExecutor;
        use cloud_terrastodon_execution::ExecutionOrigin;
        use cloud_terrastodon_execution::StreamHistory;
        use facet::Facet;
        use std::sync::Arc;
        use teamy_cancellation::CancellationToken;

        CancellationToken::new()
            .with_async_scope(async |scope| {
                let executor = CloudTerrastodonExecutor::new(
                    WorkCache::temporary()?,
                    Arc::new(AnonymousAuthenticationProvider),
                    scope,
                )
                .with_origin(ExecutionOrigin::User);
                let (_writer, history) = StreamHistory::open(CancellationToken::new());
                let old = Arc::new(ShellStream {
                    handle_id: Default::default(),
                    owner: cloud_terrastodon_execution::CallerPrincipal::Human,
                    revoked: Default::default(),
                    provider: Default::default(),
                    run_id: None,
                    job: uuid::Uuid::new_v4(),
                    history,
                    command: "fixture".to_owned(),
                    shape: Some(crate::ShellPipelineShape::List(String::SHAPE)),
                    started: std::time::Instant::now(),
                    lineage: Default::default(),
                    scalar: Default::default(),
                });
                let mut workspace = ShellVariables::default();
                for name in ["heard", "other"] {
                    workspace.set(name, CliOutput::new(ShellStreamHandle(old.clone())))?;
                }
                let plan = "$heard = $other | snapshot | background"
                    .parse::<CloudTerrastodonShellExpression>()?
                    .prepare_notebook_with_variables(&executor, Some(&workspace), false)
                    .await?;
                let mut task = workspace.clone();
                task.retain_stream_inputs(&plan);
                assert!(workspace.get("heard").is_some());
                assert!(task.get("heard").is_none());
                assert!(task.get("other").is_some());
                eyre::Ok(())
            })
            .await
    }

    #[test]
    fn notebook_variable_snapshot_preserves_type_and_owns_the_value() -> Result<()> {
        let mut variables = ShellVariables::default();
        let name = variables.store(CliOutput::facet(vec![1_u32, 2]));
        let snapshot = variables.clone();
        variables.rename(&name, "groups")?;
        let value = |variables: &ShellVariables, name: &str| {
            variables
                .get(name)
                .unwrap()
                .peek_facet()
                .unwrap()
                .get::<Vec<u32>>()
                .unwrap()
                .as_ptr()
        };
        assert_eq!(value(&variables, "groups"), value(&snapshot, &name));
        variables.remove("groups");
        assert_eq!(
            snapshot
                .get(&name)
                .unwrap()
                .peek_facet()
                .unwrap()
                .get::<Vec<u32>>()?,
            &[1, 2]
        );
        Ok(())
    }
}
