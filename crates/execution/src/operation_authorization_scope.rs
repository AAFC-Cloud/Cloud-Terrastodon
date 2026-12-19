use crate::ExecutionOrigin;
use crate::OperationAuthorizationScopeContext;
use facet::Facet;
use std::fmt;

/// Lifetime, hierarchy tier, and principal boundary over which an authorization
/// decision applies.
///
/// Four persistent tiers govern notebooks and agents with strict Human-vs-Agent
/// separation:
/// - [`Self::Global`] / [`Self::GlobalForOrigin`]
/// - [`Self::AllNotebooks`]
/// - [`Self::Notebook`] (with legacy [`Self::Thread`] normalized to
///   `Notebook { notebook_id, origin: ExecutionOrigin::Agent }`)
///
/// - [`Self::Cell`] including the owning notebook and optional expression digest
///
/// Ephemeral scopes ([`Self::CellRun`], [`Self::Session`], [`Self::Turn`], [`Self::ToolCall`]) stay in
/// memory for the active execution only.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Facet)]
#[facet(rename_all = "kebab-case")]
#[repr(u8)]
pub enum OperationAuthorizationScope {
    Global,
    GlobalForOrigin(ExecutionOrigin),
    AllNotebooks(ExecutionOrigin),
    Notebook {
        notebook_id: String,
        origin: ExecutionOrigin,
    },
    Thread(String),
    Session(ExecutionOrigin),
    CellRun {
        notebook_id: String,
        cell_id: String,
        run_id: String,
        origin: ExecutionOrigin,
    },
    Cell {
        notebook_id: String,
        cell_id: String,
        #[facet(default)]
        expression_digest: Option<String>,
        origin: ExecutionOrigin,
    },
    Turn(String),
    ToolCall(String),
    /// A concrete host-issued occurrence. The caller and enclosing scope must
    /// also match so restoring a pending review cannot transfer it.
    Attempt {
        id: uuid::Uuid,
        caller: crate::CallerPrincipal,
    },
}

impl OperationAuthorizationScope {
    pub fn one_call(request: &crate::OperationAuthorizationDecisionRequest) -> eyre::Result<Self> {
        let context = &request.scope_context;
        if let Some(id) = context.attempt_id {
            Ok(Self::Attempt {
                id,
                caller: request.effective_caller(),
            })
        } else if let Some(call) = &context.tool_call_id {
            Ok(Self::ToolCall(call.clone()))
        } else {
            Self::cell_run(context, request.origin)
        }
    }

    /// Bind to both IDs since a fork can reuse the source notebook's cell IDs.
    pub fn cell(
        context: &OperationAuthorizationScopeContext,
        origin: ExecutionOrigin,
        bind_expression: bool,
    ) -> eyre::Result<Self> {
        let (notebook_id, cell_id) = Self::cell_identity(context)?;
        Ok(Self::Cell {
            notebook_id,
            cell_id,
            origin,
            expression_digest: if bind_expression {
                Some(
                    context
                        .expression_digest
                        .clone()
                        .ok_or_else(|| eyre::eyre!("no expression available for review"))?,
                )
            } else {
                None
            },
        })
    }

    /// Limit a grant to a single play and its descendants.
    pub fn cell_run(
        context: &OperationAuthorizationScopeContext,
        origin: ExecutionOrigin,
    ) -> eyre::Result<Self> {
        let (notebook_id, cell_id) = Self::cell_identity(context)?;
        Ok(Self::CellRun {
            notebook_id,
            cell_id,
            origin,
            run_id: context
                .cell_run_id
                .clone()
                .ok_or_else(|| eyre::eyre!("no cell run in this scope"))?,
        })
    }

    fn cell_identity(
        context: &OperationAuthorizationScopeContext,
    ) -> eyre::Result<(String, String)> {
        let notebook = context
            .effective_notebook_id()
            .ok_or_else(|| eyre::eyre!("cell scope requires a notebook ID"))?;
        let cell = context
            .cell_id
            .clone()
            .ok_or_else(|| eyre::eyre!("cell scope requires a cell ID"))?;
        Ok((notebook.to_owned(), cell))
    }

    /// Report cell grants alongside their owning notebook in the permission manager.
    pub fn visible_in_notebook(&self, context: &OperationAuthorizationScopeContext) -> bool {
        match self {
            Self::Cell { notebook_id, .. } | Self::CellRun { notebook_id, .. } => {
                context.effective_notebook_id() == Some(notebook_id.as_str())
            }
            _ => self.matches(context),
        }
    }

    /// Return whether decisions at this scope should be persisted to disk.
    pub fn is_persistent(&self) -> bool {
        matches!(
            self,
            Self::Global
                | Self::GlobalForOrigin(_)
                | Self::AllNotebooks(_)
                | Self::Notebook { .. }
                | Self::Cell { .. }
                | Self::Thread(_)
        )
    }

    /// Return the principal bound to this scope when actor-separated.
    ///
    /// Legacy [`Self::Thread`] scopes belong to [`ExecutionOrigin::Agent`].
    pub fn principal(&self) -> Option<ExecutionOrigin> {
        match self {
            Self::GlobalForOrigin(origin)
            | Self::Session(origin)
            | Self::CellRun { origin, .. }
            | Self::AllNotebooks(origin)
            | Self::Notebook { origin, .. }
            | Self::Cell { origin, .. } => Some(*origin),
            Self::Attempt { caller, .. } => Some(caller.origin()),
            Self::Thread(_) => Some(ExecutionOrigin::Agent),
            Self::Global | Self::Turn(_) | Self::ToolCall(_) => None,
        }
    }

    /// Normalize legacy [`Self::Thread`] scopes loaded from older decision logs
    /// onto [`Self::Notebook`] bound to [`ExecutionOrigin::Agent`].
    pub fn normalize_legacy(self) -> Self {
        match self {
            Self::Thread(notebook_id) => Self::Notebook {
                notebook_id,
                origin: ExecutionOrigin::Agent,
            },
            other => other,
        }
    }

    /// Concise tier label for UI permissions tables and scope summaries.
    pub const fn tier_label(&self) -> &'static str {
        match self {
            Self::Global | Self::GlobalForOrigin(_) => "Global",
            Self::AllNotebooks(_) => "All notebooks",
            Self::Notebook { .. } | Self::Thread(_) => "This notebook",
            Self::Session(_) => "This session",
            Self::CellRun { .. } => "This cell run",
            Self::Cell { .. } => "This cell",
            Self::Turn(_) => "This turn",
            Self::ToolCall(_) => "Single tool call",
            Self::Attempt { .. } => "One call",
        }
    }

    /// Return whether this scope's structural identifiers match `context`,
    /// independent of principal filtering.
    pub fn matches(&self, context: &OperationAuthorizationScopeContext) -> bool {
        match self {
            Self::Global | Self::GlobalForOrigin(_) | Self::Session(_) => true,
            Self::AllNotebooks(_) => context.notebook_id.is_some(),
            Self::Notebook { notebook_id, .. } | Self::Thread(notebook_id) => {
                context.effective_notebook_id() == Some(notebook_id.as_str())
            }
            Self::Cell {
                notebook_id,
                cell_id,
                expression_digest,
                ..
            } => {
                context.effective_notebook_id() == Some(notebook_id.as_str())
                    && context.cell_id.as_ref() == Some(cell_id)
                    && expression_digest
                        .as_ref()
                        .is_none_or(|digest| context.expression_digest.as_ref() == Some(digest))
            }
            Self::CellRun {
                notebook_id,
                cell_id,
                run_id,
                ..
            } => {
                context.effective_notebook_id() == Some(notebook_id.as_str())
                    && context.cell_id.as_ref() == Some(cell_id)
                    && context.cell_run_id.as_ref() == Some(run_id)
            }
            Self::Attempt { id, .. } => context.attempt_id == Some(*id),
            Self::Turn(id) => context.turn_id.as_deref() == Some(id.as_str()),
            Self::ToolCall(id) => context.tool_call_id.as_deref() == Some(id.as_str()),
        }
    }
    pub fn matches_for_caller(
        &self,
        caller: &crate::CallerPrincipal,
        context: &OperationAuthorizationScopeContext,
    ) -> bool {
        !matches!(self,Self::Attempt{caller:bound,..} if bound!=caller)
            && self.matches_for_origin(caller.origin(), context)
    }
    /// Return whether this scope applies to both `origin` and `context`,
    /// enforcing strict Human-vs-Agent separation on principal-bound tiers.
    pub fn matches_for_origin(
        &self,
        origin: ExecutionOrigin,
        context: &OperationAuthorizationScopeContext,
    ) -> bool {
        if let Some(bound_origin) = self.principal()
            && bound_origin != origin
        {
            return false;
        }
        self.matches(context)
    }
}

impl fmt::Display for OperationAuthorizationScope {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Attempt { id, .. } => write!(f, "attempt:{id}"),
            Self::Global => f.write_str("global"),
            Self::GlobalForOrigin(origin) => write!(f, "global:{origin}"),
            Self::AllNotebooks(origin) => write!(f, "all-notebooks:{origin}"),
            Self::Notebook {
                notebook_id,
                origin,
            } => write!(f, "notebook:{notebook_id}:{origin}"),
            Self::Thread(id) => write!(f, "thread:{id}"),
            Self::Cell {
                notebook_id,
                cell_id,
                origin,
                expression_digest,
            } => {
                write!(f, "cell:{notebook_id}:{cell_id}:{origin}")?;
                if let Some(digest) = expression_digest {
                    write!(f, ":{digest}")?;
                }
                Ok(())
            }
            Self::Session(origin) => write!(f, "session:{origin}"),
            Self::CellRun {
                notebook_id,
                cell_id,
                run_id,
                origin,
            } => write!(f, "cell-run:{notebook_id}:{cell_id}:{run_id}:{origin}"),
            Self::Turn(id) => write!(f, "turn:{id}"),
            Self::ToolCall(id) => write!(f, "tool-call:{id}"),
        }
    }
}

cloud_terrastodon_registry::register_thing!(OperationAuthorizationScope);

#[cfg(test)]
mod tests {
    use super::OperationAuthorizationScope;
    use crate::ExecutionOrigin;
    use crate::OperationAuthorizationScopeContext;

    #[test]
    fn distinguishes_persistent_and_ephemeral_scopes() {
        assert!(OperationAuthorizationScope::Global.is_persistent());
        assert!(
            OperationAuthorizationScope::GlobalForOrigin(ExecutionOrigin::User).is_persistent()
        );
        assert!(OperationAuthorizationScope::AllNotebooks(ExecutionOrigin::Agent).is_persistent());
        assert!(
            OperationAuthorizationScope::Notebook {
                notebook_id: "nb-1".to_owned(),
                origin: ExecutionOrigin::User,
            }
            .is_persistent()
        );
        assert!(OperationAuthorizationScope::Thread("thread-1".to_owned()).is_persistent());
        assert!(
            OperationAuthorizationScope::Cell {
                notebook_id: "nb-1".to_owned(),
                expression_digest: None,
                cell_id: "cell-1".to_owned(),
                origin: ExecutionOrigin::User,
            }
            .is_persistent()
        );
        assert!(!OperationAuthorizationScope::Turn("turn-1".to_owned()).is_persistent());
        assert!(!OperationAuthorizationScope::ToolCall("call-1".to_owned()).is_persistent());
    }

    #[test]
    fn matches_scope_against_ambient_context_and_separates_principals() {
        let context = OperationAuthorizationScopeContext::default()
            .with_notebook_id("nb-1")
            .with_cell_id("cell-7")
            .with_thread_id("nb-1")
            .with_turn_id("turn-2")
            .with_tool_call_id("call-3");

        assert!(
            OperationAuthorizationScope::Global.matches_for_origin(ExecutionOrigin::User, &context)
        );
        assert!(
            OperationAuthorizationScope::Global
                .matches_for_origin(ExecutionOrigin::Agent, &context)
        );

        let user_global = OperationAuthorizationScope::GlobalForOrigin(ExecutionOrigin::User);
        assert!(user_global.matches_for_origin(ExecutionOrigin::User, &context));
        assert!(!user_global.matches_for_origin(ExecutionOrigin::Agent, &context));

        let all_agent = OperationAuthorizationScope::AllNotebooks(ExecutionOrigin::Agent);
        assert!(all_agent.matches_for_origin(ExecutionOrigin::Agent, &context));
        assert!(!all_agent.matches_for_origin(ExecutionOrigin::User, &context));

        let user_nb = OperationAuthorizationScope::Notebook {
            notebook_id: "nb-1".to_owned(),
            origin: ExecutionOrigin::User,
        };
        assert!(user_nb.matches_for_origin(ExecutionOrigin::User, &context));
        assert!(!user_nb.matches_for_origin(ExecutionOrigin::Agent, &context));

        let legacy_thread = OperationAuthorizationScope::Thread("nb-1".to_owned());
        assert!(legacy_thread.matches_for_origin(ExecutionOrigin::Agent, &context));
        assert!(!legacy_thread.matches_for_origin(ExecutionOrigin::User, &context));
        assert_eq!(
            legacy_thread.normalize_legacy(),
            OperationAuthorizationScope::Notebook {
                notebook_id: "nb-1".to_owned(),
                origin: ExecutionOrigin::Agent,
            }
        );

        let user_cell = OperationAuthorizationScope::Cell {
            notebook_id: "nb-1".to_owned(),
            expression_digest: None,
            cell_id: "cell-7".to_owned(),
            origin: ExecutionOrigin::User,
        };
        assert!(user_cell.matches_for_origin(ExecutionOrigin::User, &context));
        assert!(!user_cell.matches_for_origin(ExecutionOrigin::Agent, &context));

        assert!(OperationAuthorizationScope::Turn("turn-2".to_owned()).matches(&context));
        assert!(!OperationAuthorizationScope::Turn("turn-other".to_owned()).matches(&context));
        assert!(OperationAuthorizationScope::ToolCall("call-3".to_owned()).matches(&context));
        assert!(!OperationAuthorizationScope::ToolCall("call-other".to_owned()).matches(&context));

        let empty = OperationAuthorizationScopeContext::default();
        assert!(OperationAuthorizationScope::Global.matches(&empty));
        assert!(!all_agent.matches_for_origin(ExecutionOrigin::Agent, &empty));
        assert!(!user_nb.matches_for_origin(ExecutionOrigin::User, &empty));
        assert!(!user_cell.matches_for_origin(ExecutionOrigin::User, &empty));
    }

    #[test]
    fn cell_run_does_not_authorize_a_replay_or_fork() -> eyre::Result<()> {
        let context = OperationAuthorizationScopeContext::default()
            .with_notebook_id("original")
            .with_cell_id("cell")
            .with_new_cell_run("abc".into());
        let grant = OperationAuthorizationScope::CellRun {
            notebook_id: "original".into(),
            cell_id: "cell".into(),
            run_id: context.cell_run_id.clone().unwrap(),
            origin: ExecutionOrigin::User,
        };
        assert!(!grant.is_persistent());
        assert!(grant.matches(&context));
        assert!(!grant.matches(&context.clone().with_new_cell_run("abc".into())));
        assert!(!grant.matches(&context.clone().with_notebook_id("fork")));
        let mut cell = OperationAuthorizationScope::Cell {
            notebook_id: "original".into(),
            cell_id: "cell".into(),
            origin: ExecutionOrigin::User,
            expression_digest: None,
        };
        assert!(cell.matches(&context.clone().with_new_cell_run("changed".into())));
        assert!(!cell.matches(&context.clone().with_notebook_id("fork")));
        if let OperationAuthorizationScope::Cell {
            expression_digest, ..
        } = &mut cell
        {
            *expression_digest = Some("abc".into());
        }
        let encoded = facet_json::to_string(&cell)?;
        let restored: OperationAuthorizationScope = facet_json::from_str(&encoded)?;
        assert!(restored.matches(&context));
        assert!(!restored.matches(&context.clone().with_new_cell_run("changed".into())));
        Ok(())
    }

    #[test]
    fn formats_scopes_for_diagnostics() {
        assert_eq!(OperationAuthorizationScope::Global.to_string(), "global");
        assert_eq!(
            OperationAuthorizationScope::GlobalForOrigin(ExecutionOrigin::User).to_string(),
            "global:user"
        );
        assert_eq!(
            OperationAuthorizationScope::AllNotebooks(ExecutionOrigin::Agent).to_string(),
            "all-notebooks:agent"
        );
        assert_eq!(
            OperationAuthorizationScope::Notebook {
                notebook_id: "nb-1".to_owned(),
                origin: ExecutionOrigin::User,
            }
            .to_string(),
            "notebook:nb-1:user"
        );
        assert_eq!(
            OperationAuthorizationScope::Thread("abc".to_owned()).to_string(),
            "thread:abc"
        );
        assert_eq!(
            OperationAuthorizationScope::Cell {
                notebook_id: "nb-1".to_owned(),
                expression_digest: None,
                cell_id: "c1".to_owned(),
                origin: ExecutionOrigin::User,
            }
            .to_string(),
            "cell:nb-1:c1:user"
        );
        assert_eq!(
            OperationAuthorizationScope::Turn("def".to_owned()).to_string(),
            "turn:def"
        );
        assert_eq!(
            OperationAuthorizationScope::ToolCall("ghi".to_owned()).to_string(),
            "tool-call:ghi"
        );
    }
}
