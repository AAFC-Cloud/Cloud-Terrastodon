use crate::shell_children::ShellChildren;
use crate::shell_pipeline_stage::ShellPipelineStage;
use crate::shell_row_expression::ShellRowExpression;
use crate::shell_row_operation::ShellRowOperation;
use crate::shell_row_operator::ShellRowOperator;
use crate::shell_row_program::ShellRowProgram;
use crate::shell_row_value_expression::ShellRowValueExpression as Predicate;
use cloud_terrastodon_azure::SubscriptionId;
use std::collections::BTreeSet;

/// A proof over the original typed identity. The same set is the executable
/// predicate. Unsupported syntax yields no proof, including an unknown arm.
pub(crate) struct SubscriptionFilter(BTreeSet<SubscriptionId>);

impl SubscriptionFilter {
    pub(crate) fn lower(stage: &ShellPipelineStage) -> Option<Self> {
        if !stage.global_args.is_empty()
            || !matches!(
                stage.args.shell_command(),
                Some(crate::ShellCommand::Where(_))
            )
        {
            return None;
        }
        let ShellChildren::Rows {
            program,
            operation: ShellRowOperation::Filter,
            ..
        } = stage.args.children().ok()?
        else {
            return None;
        };
        let ShellRowProgram::Expression(ShellRowExpression::Value(expression)) = program.as_ref()
        else {
            return None;
        };
        Self::prove(expression)
    }

    fn prove(predicate: &Predicate) -> Option<Self> {
        match predicate {
            Predicate::Binary {
                left,
                operator: ShellRowOperator::Equal,
                right,
            } => {
                let (Predicate::Reference(reference), Predicate::Literal(value)) =
                    (&**left, &**right)
                else {
                    return None;
                };
                if reference.current_item_path()? != "id.subscription_id" {
                    return None;
                }
                let text = value.as_string()?;
                let literal = text.as_str();
                let id = literal.parse::<SubscriptionId>().ok()?;
                // Keep the shell's case-sensitive string equality. A label, an
                // expanded path and a noncanonical GUID cannot witness this ID.
                (id.to_string() == literal).then(|| Self(BTreeSet::from([id])))
            }
            Predicate::All(parts) => {
                let (first, rest) = parts.split_first()?;
                let mut bound = Self::prove(first)?;
                for part in rest {
                    let other = Self::prove(part)?;
                    bound.0.retain(|id| other.contains(id));
                }
                Some(bound)
            }
            _ => None,
        }
    }

    pub(crate) fn contains(&self, id: &SubscriptionId) -> bool {
        self.0.contains(id)
    }
    pub(crate) fn covered_by(&self, allowed: &BTreeSet<SubscriptionId>) -> bool {
        self.0.is_subset(allowed)
    }

    pub(crate) fn subscriptions(&self) -> &BTreeSet<SubscriptionId> {
        &self.0
    }
}
