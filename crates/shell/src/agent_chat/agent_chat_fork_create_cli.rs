use super::ChatEdit;
use super::ChatFork;
use crate::AgentApprovalStore;
use crate::agent_chat::ChatChange;
use cloud_terrastodon_app::CliOutput;
use cloud_terrastodon_execution::ExecutionOrigin;
use eyre::Result;
use facet::Facet;
use jiff::Timestamp;

/// Create an independent chat from a context window.
#[derive(Debug, Facet)]
pub struct AgentChatForkCreateArgs {
    /// Parent chat to fork.
    #[facet(figue::positional)]
    pub chat_id: crate::AgentChatThreadId,
    /// Parent revision to fork from. Defaults to the latest revision.
    #[facet(figue::named, default)]
    pub revision: Option<u64>,
    /// Title for the new chat. Defaults to a title derived from the parent.
    #[facet(figue::named, default)]
    pub title: Option<crate::AgentChatThreadTitle>,
    /// Snapshot a named variable from this live workspace into the child on this host.
    /// Repeat for additional values. No live handles or credentials are transferred.
    #[facet(figue::named, default)]
    pub copy_variable: Vec<String>,
}

impl AgentChatForkCreateArgs {
    pub(crate) async fn invoke(
        self,
        rules: &AgentApprovalStore,
        origin: ExecutionOrigin,
        executor: Option<&cloud_terrastodon_execution::CloudTerrastodonExecutor>,
        variables: Option<&crate::ShellVariables>,
    ) -> Result<CliOutput> {
        let store = rules.chats();
        let parent = store.at(self.chat_id, self.revision)?;
        let mut copied = crate::ShellVariables::default();
        for name in &self.copy_variable {
            let name = name.trim_start_matches('$');
            eyre::ensure!(copied.get(name).is_none(), "Conflicting variable {name}");
            let value = variables
                .and_then(|v| v.get(name))
                .ok_or_else(|| eyre::eyre!("No variable {name} in this live workspace"))?;
            if let Some(stream) = crate::shell_stream::handle(value) {
                eyre::ensure!(
                    copied.get(&format!("{name}_job")).is_none(),
                    "Conflicting job metadata for {name}"
                );
                let executor = executor.ok_or_else(|| {
                    eyre::eyre!("Copying a live stream requires the authenticated workspace")
                })?;
                let (rows, metadata) = stream.snapshot_for_fork(value, executor).await?;
                copied.set(name, rows)?;
                copied.set(&format!("{name}_job"), metadata)?;
            } else {
                if value.historical_receipt().is_some() {
                    let executor = executor.ok_or_else(|| {
                        eyre::eyre!("Copying a receipt requires the authenticated workspace")
                    })?;
                    let request = crate::shell_stream::fork_snapshot_request(value, executor)?;
                    crate::pipeline_authorization::admit_direct(executor, &request).await?;
                }
                copied.set(
                    name,
                    independent_value(value)?.with_provenance(value.provenance().clone()),
                )?;
            }
        }
        let title = self
            .title
            .map(|title| title.to_string())
            .unwrap_or_else(|| format!("Fork of {}", parent.status.title));
        let child = store.create_with_profile(
            parent.status.model.clone(),
            title,
            parent.system_prompt.clone(),
            origin,
            parent.status.profile.clone(),
        )?;
        let fork = ChatFork {
            parent_chat_id: self.chat_id,
            source_revision: parent.status.revision,
            created_at: Timestamp::now(),
        };
        let linked = store.append(
            child.chat_id,
            Some(child.revision),
            origin,
            ChatChange::Edit(ChatEdit::ForkCreated(fork)),
        )?;
        let updated = store.append(
            child.chat_id,
            Some(linked.status.revision),
            origin,
            ChatChange::ReplaceContext(parent.messages),
        )?;
        if !self.copy_variable.is_empty() {
            *store.session(child.chat_id)?.variables.try_lock()? = copied;
        }
        Ok(CliOutput::facet(updated.status))
    }
}

// Copy only plain data. A cloned CliOutput may otherwise share an Arc-backed
// connection, credential or cancellation handle with the parent.
fn independent_value(output: &CliOutput) -> Result<CliOutput> {
    let peek = output
        .peek_facet()
        .ok_or_else(|| eyre::eyre!("Value has no copyable data"))?;
    macro_rules! copy_data {
        ($($ty:ty),*) => {$(
            if let Ok(value) = peek.get::<$ty>() {
                return Ok(CliOutput::facet(value.clone()));
            }
        )*}
    }
    copy_data!(
        String,
        bool,
        u8,
        u16,
        u32,
        u64,
        i8,
        i16,
        i32,
        i64,
        f32,
        f64,
        Vec<String>,
        facet_value::Value,
        Vec<facet_value::Value>
    );
    eyre::bail!("This value requires explicit projection to plain data before copying");
}

#[test]
fn fork_preserves_a_plain_value_after_the_source_is_dropped() -> Result<()> {
    let original = CliOutput::facet(vec![String::from("hello")]);
    let copy = independent_value(&original)?;
    drop(original);
    assert_eq!(
        copy.peek_facet().unwrap().get::<Vec<String>>().unwrap(),
        &["hello"]
    );
    assert!(independent_value(&CliOutput::none()).is_err());
    Ok(())
}

cloud_terrastodon_registry::register_thing!(AgentChatForkCreateArgs);
cloud_terrastodon_registry::register_agent_command!(
    AgentChatForkCreateArgs,
    ask_by_default: true,
    effects = [Write],
);
