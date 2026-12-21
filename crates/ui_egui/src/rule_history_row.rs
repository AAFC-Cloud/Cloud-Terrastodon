use crate::chat_view::ChatView;
use crate::notebook_view::NotebookView;
use crate::portal_tab_target::PortalTabTarget;
use crate::registry_view::RegistryView;
use cloud_terrastodon_execution::ExpressionSurface;
use cloud_terrastodon_registry::RegisteredShape;
use cloud_terrastodon_shell::RuleHistoryEntry;
use cloud_terrastodon_shell::RulePhase;
use eframe::egui::Id;
use facet::Facet;

/// Searchable view of one check. Resolve type identities once when refreshing
/// the table, leaving historical names visible when their build is unavailable.
#[derive(Facet)]
pub(crate) struct RuleHistoryRow {
    pub check: RuleHistoryEntry,
    pub gate: &'static str,
    pub source: &'static str,
    pub rules: String,
    pub argument_types: String,
    pub operation_type: Option<RegisteredShape>,
}

impl From<RuleHistoryEntry> for RuleHistoryRow {
    fn from(check: RuleHistoryEntry) -> Self {
        Self {
            gate: match check.phase {
                RulePhase::Admission => "Execution",
                RulePhase::Disclosure => "Disclosure",
            },
            source: match check.surface {
                ExpressionSurface::AgentChat => "Chat",
                ExpressionSurface::NotebookCell => "Notebook",
                _ => "Shell",
            },
            rules: if check.contributions.is_empty() {
                "—".to_owned()
            } else {
                check
                    .contributions
                    .iter()
                    .map(|rule| rule.id.as_str())
                    .collect::<Vec<_>>()
                    .join(", ")
            },
            argument_types: check.argument_shapes.join(", "),
            operation_type: check.operation.parse().ok(),
            check,
        }
    }
}

impl RuleHistoryRow {
    pub fn id(&self) -> Id {
        Id::new((
            self.check.checked_at,
            self.check.attempt_id,
            self.check.phase,
            self.check.call,
            self.check.run,
            &self.check.operation,
        ))
    }

    pub fn operation_target(&self) -> Option<PortalTabTarget> {
        Some(RegistryView::Definition(self.operation_type?).target())
    }

    pub fn source_target(&self) -> Option<PortalTabTarget> {
        match self.check.surface {
            ExpressionSurface::AgentChat => Some(PortalTabTarget::Chat {
                id: self.check.chat?,
                view: ChatView::Conversation,
            }),
            ExpressionSurface::NotebookCell => {
                Some(NotebookView::Editor.target(self.check.notebook?))
            }
            _ => None,
        }
    }

    pub fn rule_target(&self) -> Option<PortalTabTarget> {
        let [contribution] = self.check.contributions.as_slice() else {
            return None;
        };
        Some(PortalTabTarget::RuleProfile {
            profile: self.check.profile.clone(),
            rule: Some(contribution.id.clone()),
        })
    }
}
