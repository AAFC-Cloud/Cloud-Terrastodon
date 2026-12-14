use cloud_terrastodon_execution::ExecutionOrigin;
use cloud_terrastodon_execution::OperationAuthorizationScope;
use cloud_terrastodon_execution::OperationAuthorizationScopeContext;
use eyre::Report;
use eyre::Result;
use eyre::eyre;
use facet::Facet;
use std::fmt;
use std::str::FromStr;

/// CLI scope selector accepted by `permit --scope` and `deny --scope` inside rule evaluation.
///
/// Parses user-facing scope names (`global`, `all-notebooks`, `notebook`, `thread`,
/// `cell`, `turn`, or `tool-call`) and resolves them against the active request's
/// principal and ambient [`OperationAuthorizationScopeContext`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Facet)]
#[facet(proxy = String)]
#[repr(u8)]
pub enum RuleDecisionScopeArg {
    Global,
    AllNotebooks,
    Notebook,
    Thread,
    Cell,
    CellRun,
    Session,
    Turn,
    ToolCall,
}

impl RuleDecisionScopeArg {
    /// Resolve this CLI scope selector to a concrete [`OperationAuthorizationScope`]
    /// using identifiers from the evaluated request's scope context.
    pub fn resolve(
        self,
        context: &OperationAuthorizationScopeContext,
    ) -> Result<OperationAuthorizationScope> {
        self.resolve_for_origin(ExecutionOrigin::Agent, context)
    }

    /// Resolve this CLI scope selector bound to `origin` and `context`.
    pub fn resolve_for_origin(
        self,
        origin: ExecutionOrigin,
        context: &OperationAuthorizationScopeContext,
    ) -> Result<OperationAuthorizationScope> {
        match self {
            Self::Global => Ok(OperationAuthorizationScope::Global),
            Self::AllNotebooks => Ok(OperationAuthorizationScope::AllNotebooks(origin)),
            Self::Notebook => context
                .effective_notebook_id()
                .map(|notebook_id| OperationAuthorizationScope::Notebook {
                    notebook_id: notebook_id.to_owned(),
                    origin,
                })
                .ok_or_else(|| {
                    eyre!(
                        "--scope notebook requires an active notebook ID in the request scope context"
                    )
                }),
            Self::Thread => context
                .thread_id
                .clone()
                .map(OperationAuthorizationScope::Thread)
                .ok_or_else(|| {
                    eyre!(
                        "--scope thread requires an active thread ID in the request scope context"
                    )
                }),
            Self::Cell => OperationAuthorizationScope::cell(context, origin, false),
            Self::CellRun => OperationAuthorizationScope::cell_run(context, origin),
            Self::Session => Ok(OperationAuthorizationScope::Session(origin)),
            Self::Turn => context
                .turn_id
                .clone()
                .map(OperationAuthorizationScope::Turn)
                .ok_or_else(|| {
                    eyre!("--scope turn requires an active turn ID in the request scope context")
                }),
            Self::ToolCall => context
                .tool_call_id
                .clone()
                .map(OperationAuthorizationScope::ToolCall)
                .ok_or_else(|| {
                    eyre!(
                        "--scope tool-call requires an active tool-call ID in the request scope context"
                    )
                }),
        }
    }
}

impl fmt::Display for RuleDecisionScopeArg {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(match self {
            Self::Global => "global",
            Self::AllNotebooks => "all-notebooks",
            Self::Notebook => "notebook",
            Self::Thread => "thread",
            Self::Cell => "cell",
            Self::CellRun => "cell-run",
            Self::Session => "session",
            Self::Turn => "turn",
            Self::ToolCall => "tool-call",
        })
    }
}

impl FromStr for RuleDecisionScopeArg {
    type Err = Report;

    fn from_str(value: &str) -> Result<Self> {
        match value.trim().to_ascii_lowercase().as_str() {
            "global" => Ok(Self::Global),
            "all-notebooks" | "all_notebooks" => Ok(Self::AllNotebooks),
            "notebook" => Ok(Self::Notebook),
            "thread" => Ok(Self::Thread),
            "cell" => Ok(Self::Cell),
            "cell-run" => Ok(Self::CellRun),
            "session" => Ok(Self::Session),
            "turn" => Ok(Self::Turn),
            "tool-call" | "tool_call" => Ok(Self::ToolCall),
            _ => Err(eyre!(
                "rule decision scope {value:?} must be global, all-notebooks, notebook, thread, cell, cell-run, session, turn, or tool-call"
            )),
        }
    }
}

impl TryFrom<String> for RuleDecisionScopeArg {
    type Error = Report;

    fn try_from(value: String) -> Result<Self> {
        value.parse()
    }
}

impl From<&RuleDecisionScopeArg> for String {
    fn from(value: &RuleDecisionScopeArg) -> Self {
        value.to_string()
    }
}

cloud_terrastodon_registry::register_thing!(RuleDecisionScopeArg);

#[cfg(test)]
mod tests {
    use super::RuleDecisionScopeArg;
    use cloud_terrastodon_execution::ExecutionOrigin;
    use cloud_terrastodon_execution::OperationAuthorizationScope;
    use cloud_terrastodon_execution::OperationAuthorizationScopeContext;
    use eyre::Result;

    #[test]
    fn parses_displays_and_round_trips_scope_names() -> Result<()> {
        for (raw, expected, canonical) in [
            ("global", RuleDecisionScopeArg::Global, "global"),
            (
                "all-notebooks",
                RuleDecisionScopeArg::AllNotebooks,
                "all-notebooks",
            ),
            (
                "all_notebooks",
                RuleDecisionScopeArg::AllNotebooks,
                "all-notebooks",
            ),
            ("notebook", RuleDecisionScopeArg::Notebook, "notebook"),
            ("thread", RuleDecisionScopeArg::Thread, "thread"),
            ("cell", RuleDecisionScopeArg::Cell, "cell"),
            ("cell-run", RuleDecisionScopeArg::CellRun, "cell-run"),
            ("session", RuleDecisionScopeArg::Session, "session"),
            ("turn", RuleDecisionScopeArg::Turn, "turn"),
            ("tool-call", RuleDecisionScopeArg::ToolCall, "tool-call"),
            ("tool_call", RuleDecisionScopeArg::ToolCall, "tool-call"),
        ] {
            let parsed: RuleDecisionScopeArg = raw.parse()?;
            assert_eq!(parsed, expected);
            assert_eq!(parsed.to_string(), canonical);
            let encoded = facet_json::to_string(&parsed)?;
            assert_eq!(encoded, format!("\"{canonical}\""));
            let decoded: RuleDecisionScopeArg = facet_json::from_str(&encoded)?;
            assert_eq!(decoded, expected);
        }
        assert!("unknown".parse::<RuleDecisionScopeArg>().is_err());
        Ok(())
    }

    #[test]
    fn resolves_scopes_against_ambient_context_and_rejects_missing_ids() -> Result<()> {
        let context = OperationAuthorizationScopeContext::default()
            .with_notebook_id("nb-1")
            .with_cell_id("cell-4")
            .with_thread_id("thread-1")
            .with_turn_id("turn-2")
            .with_tool_call_id("call-3");

        assert_eq!(
            RuleDecisionScopeArg::Global.resolve(&context)?,
            OperationAuthorizationScope::Global
        );
        assert_eq!(
            RuleDecisionScopeArg::AllNotebooks
                .resolve_for_origin(ExecutionOrigin::User, &context)?,
            OperationAuthorizationScope::AllNotebooks(ExecutionOrigin::User)
        );
        assert_eq!(
            RuleDecisionScopeArg::Notebook.resolve_for_origin(ExecutionOrigin::User, &context)?,
            OperationAuthorizationScope::Notebook {
                notebook_id: "nb-1".to_owned(),
                origin: ExecutionOrigin::User,
            }
        );
        assert_eq!(
            RuleDecisionScopeArg::Thread.resolve(&context)?,
            OperationAuthorizationScope::Thread("thread-1".to_owned())
        );
        assert_eq!(
            RuleDecisionScopeArg::Cell.resolve_for_origin(ExecutionOrigin::User, &context)?,
            OperationAuthorizationScope::Cell {
                notebook_id: "nb-1".to_owned(),
                expression_digest: None,
                cell_id: "cell-4".to_owned(),
                origin: ExecutionOrigin::User,
            }
        );
        assert_eq!(
            RuleDecisionScopeArg::Turn.resolve(&context)?,
            OperationAuthorizationScope::Turn("turn-2".to_owned())
        );
        assert_eq!(
            RuleDecisionScopeArg::ToolCall.resolve(&context)?,
            OperationAuthorizationScope::ToolCall("call-3".to_owned())
        );

        let empty = OperationAuthorizationScopeContext::default();
        assert_eq!(
            RuleDecisionScopeArg::Global.resolve(&empty)?,
            OperationAuthorizationScope::Global
        );
        assert!(RuleDecisionScopeArg::Notebook.resolve(&empty).is_err());
        assert!(RuleDecisionScopeArg::Thread.resolve(&empty).is_err());
        assert!(RuleDecisionScopeArg::Cell.resolve(&empty).is_err());
        assert!(RuleDecisionScopeArg::Turn.resolve(&empty).is_err());
        assert!(RuleDecisionScopeArg::ToolCall.resolve(&empty).is_err());
        Ok(())
    }
}
