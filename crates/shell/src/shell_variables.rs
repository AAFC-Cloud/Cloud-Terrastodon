use crate::NotebookCellId;
use crate::NotebookSessionOutputs;
use crate::ShellVariableFrame;
use cloud_terrastodon_app::CliOutput;
use eyre::Result;
use eyre::ensure;
use jiff::Timestamp;
use std::collections::BTreeMap;
use std::sync::Arc;
use std::sync::atomic::AtomicU64;
use std::sync::atomic::Ordering;

/// Named, typed values owned by the user's shell session.
#[derive(Clone)]
pub struct ShellVariables {
    /// Default target of profile simulations in this session.
    pub rule_profile: crate::CommandProfileId,
    /// Cell results belong to the session, including its nested read-only scopes.
    pub notebook_outputs: Arc<NotebookSessionOutputs>,
    pub writers: BTreeMap<String, NotebookCellId>,
    pub restored: BTreeMap<NotebookCellId, Timestamp>,
    pub restore_errors: Vec<String>,
    pub(crate) restored_bindings: std::collections::BTreeSet<String>,
    temporary_names: std::collections::BTreeSet<String>,
    pub(crate) changed_names: std::collections::BTreeSet<String>,
    pub(crate) standalone: bool,
    frames: Vec<ShellVariableFrame>,
    next_temporary: u64,
    bindings_revision: u64,
    pub(crate) streams: crate::shell_stream::StreamIndex,
}

impl Default for ShellVariables {
    fn default() -> Self {
        Self {
            rule_profile: Default::default(),
            notebook_outputs: Arc::default(),
            writers: Default::default(),
            restored: Default::default(),
            restore_errors: Vec::new(),
            restored_bindings: Default::default(),
            temporary_names: Default::default(),
            changed_names: Default::default(),
            standalone: false,
            frames: vec![ShellVariableFrame::default()],
            next_temporary: 0,
            bindings_revision: 0,
            streams: Default::default(),
        }
    }
}
impl ShellVariables {
    /// Changes when bindings in this workspace are edited or replaced, including
    /// a new value with the same name and type. Live stream arrivals are separate.
    pub fn bindings_revision(&self) -> u64 {
        self.bindings_revision
    }

    fn bindings_changed(&mut self) {
        // Two snapshots can diverge after the same number of writes. A shared
        // sequence keeps their preview cache keys distinct across clones and reopens.
        static REVISION: AtomicU64 = AtomicU64::new(1);
        self.bindings_revision = REVISION.fetch_add(1, Ordering::Relaxed);
    }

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
        self.bindings_changed();
        Ok(())
    }
    pub fn pop_to_depth(&mut self, target_depth: usize) {
        while self.depth() > target_depth {
            self.frames.pop();
            self.bindings_changed();
        }
    }
    fn top(&mut self) -> &mut ShellVariableFrame {
        self.bindings_changed();
        let depth = self.depth();
        &mut self.frames[depth]
    }
    pub(crate) fn row_scope(&self) -> Self {
        let mut child = self.clone();
        child.push_scope();
        child
    }

    /// A concurrent producer can resolve job IDs without sharing the consumer's
    /// mutable variable frames or keeping unrelated background jobs alive.
    pub(crate) fn stream_view(&self) -> Self {
        Self {
            rule_profile: self.rule_profile.clone(),
            streams: self.streams.clone(),
            notebook_outputs: self.notebook_outputs.clone(),
            ..Self::default()
        }
    }

    /// Release unrelated stream owners from the per-invocation workspace copy.
    /// The plan is already prepared, so assignment targets can be distinguished
    /// from sources, including reads of the previous value on the right hand side.
    pub fn retain_stream_inputs(&mut self, plan: &crate::CloudTerrastodonPreparedShellExpression) {
        fn reads(plan: &crate::CloudTerrastodonPreparedShellExpression, name: &str) -> bool {
            use crate::shell_execution_plan::ShellExecutionPlan;
            let ShellExecutionPlan::Pipeline {
                commands,
                following,
                ..
            } = &plan.execution
            else {
                return false;
            };
            commands.iter().any(|call| {
                call.command().reads_workspace(name)
                    || call.children().any(|child| reads(child, name))
            }) || following.iter().any(|stmt| reads(stmt, name))
        }
        self.bindings_changed();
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

    /// Stable across unrelated edits, unique for each assignment including
    /// replacement by a value with the same name and shape.
    pub fn binding_generation(&self, name: &str) -> Option<u64> {
        self.frames
            .iter()
            .rev()
            .find(|frame| frame.values.contains_key(name))?
            .generations
            .get(name)
            .copied()
    }

    fn bind(&mut self, name: String, value: CliOutput) {
        self.bindings_changed();
        let index = self.depth();
        let frame = &mut self.frames[index];
        frame
            .generations
            .insert(name.clone(), self.bindings_revision);
        frame.values.insert(name, value);
    }

    /// Assign or replace one workspace binding while preserving its typed value.
    pub fn set(&mut self, name: &str, value: CliOutput) -> Result<()> {
        let name = Self::validate_name(name)?;
        if self.depth() == 0 {
            self.restored_bindings.remove(name);
            self.temporary_names.remove(name);
            self.changed_names.insert(name.to_owned());
            self.writers.remove(name);
        }
        self.bind(name.to_owned(), value);
        Ok(())
    }

    pub fn store(&mut self, value: CliOutput) -> String {
        self.store_avoiding(value, |_| false)
    }

    /// Prompt targets must remain unassigned until a user submits them.
    pub fn store_avoiding(&mut self, value: CliOutput, reserved: impl Fn(&str) -> bool) -> String {
        loop {
            self.next_temporary += 1;
            let name = format!("temp{}", self.next_temporary);
            if self.get(&name).is_none() && !reserved(&name) {
                if self.depth() == 0 {
                    self.temporary_names.insert(name.clone());
                }
                self.bind(name.clone(), value);
                return name;
            }
        }
    }

    /// Saved human bindings do not grant read access to a nested agent.
    pub fn restrict_for_agent(&mut self) {
        for frame in &mut self.frames {
            frame.values.retain(|name, value| {
                !self.restored_bindings.contains(name) && !value.provenance().has_hidden_content()
            });
        }
        self.writers.clear();
        self.restore_errors.clear();
        self.restored_bindings.clear();
        self.bindings_changed();
    }

    pub fn begin_tracking_assignments(&mut self) {
        self.changed_names.clear();
    }
    pub fn changed_bindings(&self) -> impl Iterator<Item = &String> {
        self.changed_names.iter()
    }
    pub fn promote_variable(&mut self, name: &str) {
        self.temporary_names.remove(name);
    }
    pub fn is_temporary(&self, name: &str) -> bool {
        self.temporary_names.contains(name)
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
        let Some(value) = self.frames.iter_mut().rev().find_map(|f| {
            f.generations.remove(old_name.trim());
            f.values.remove(old_name.trim())
        }) else {
            eyre::bail!("Variable {old_name:?} does not exist");
        };
        if self.restored_bindings.remove(old_name) {
            self.restored_bindings.insert(name.to_owned());
        }
        self.temporary_names.remove(old_name);
        if let Some(id) = self.writers.remove(old_name) {
            self.writers.insert(name.to_owned(), id);
        }
        self.bind(name.to_owned(), value);
        Ok(())
    }

    pub fn unset(&mut self, name: &str) -> bool {
        if self.depth() == 0 {
            self.changed_names.insert(name.trim().to_owned());
            self.writers.remove(name.trim());
        }
        let frame = self.top();
        frame.generations.remove(name.trim());
        frame.values.remove(name.trim()).is_some()
    }

    pub fn remove(&mut self, name: &str) {
        self.writers.remove(name.trim());
        self.bindings_changed();
        self.frames.iter_mut().rev().find_map(|f| {
            f.generations.remove(name.trim());
            f.values.remove(name.trim())
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn favorites_temporary_variables_respect_prompts_and_individual_generations() -> Result<()> {
        let mut vars = ShellVariables::default();
        vars.set("temp2", CliOutput::facet(2_u64))?;
        let name = vars.store_avoiding(CliOutput::facet(3_u64), |name| name == "temp1");
        assert_eq!(name, "temp3");
        let first = vars.binding_generation(&name).unwrap();
        vars.store(CliOutput::facet(4_u64));
        assert_eq!(vars.binding_generation(&name), Some(first));
        vars.rename(&name, "saved")?;
        assert_eq!(vars.binding_generation(&name), None);
        vars.rename("saved", &name)?;
        assert_ne!(vars.binding_generation(&name), Some(first));
        let previous = vars.binding_generation(&name);
        vars.set(&name, CliOutput::facet(5_u64))?;
        assert_ne!(vars.binding_generation(&name), previous);
        vars.remove(&name);
        assert_eq!(vars.binding_generation(&name), None);
        Ok(())
    }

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
                let old = ShellStream::fixture(
                    executor.caller().clone(),
                    history,
                    Some(crate::ShellPipelineShape::List(String::SHAPE)),
                );
                let mut workspace = ShellVariables::default();
                for name in ["heard", "other"] {
                    workspace.set(name, ShellStreamHandle(old.clone()).into_output())?;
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
