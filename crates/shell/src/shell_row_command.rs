use crate::AgentShellCommand;
use crate::AgentShellStage;
use crate::PipelineInput;
use crate::SelectCommand;
use crate::ShellPipelineShape;
use crate::ShellVariables;
use crate::shell_list_view::ShellListView;
use crate::shell_row_reference::ShellRowReference;
use crate::shell_row_scope::ShellRowScope;
use crate::shell_row_scope::ShellRowShapeScope;
use crate::shell_row_value_expression::ShellRowValueExpression;
use crate::shell_selector::ShellSelector;
use crate::shell_splat::ShellSplat;
use crate::shell_token::ShellToken;
use crate::shell_variable_reference::ShellVariableReference;
use cloud_terrastodon_execution::ValueProvenance;
use eyre::Result;
use eyre::WrapErr;
use eyre::bail;
use eyre::ensure;
use eyre::eyre;
use facet::Def;
use facet::Facet;
use facet::Field;
use facet::Shape;
use facet::Type;
use facet::UserType;
use facet_reflect::Peek;
use facet_value::Value;
use facet_value::peek_to_value;
use std::collections::BTreeSet;

/// A fixed command path with named flags and optional row-bound arguments.
pub(crate) struct ShellRowCommand {
    pub arguments: Vec<String>,
    pub splats: Vec<ShellRowReference>,
    pub explicit_flags: BTreeSet<String>,
    pub command: Option<&'static AgentShellCommand>,
    /// Includes the provider build key. Recheck it after binding every row.
    pub provider: Option<Box<AgentShellStage>>,
    pub needs_text: bool,
    /// The registered result when row-bound arguments prevent concrete parsing.
    pub output_shape: Option<&'static Shape>,
}

impl ShellRowCommand {
    /// Parse a named workspace variable reference (such as `$model` or `$model.name`)
    /// without method calls, returning `Ok(None)` for row bindings or plain literals.
    pub(crate) fn parse_workspace_reference(
        token: &str,
    ) -> Result<Option<ShellVariableReference<'_>>> {
        if token.starts_with("@$") || ShellRowReference::starts_reference(token) {
            return Ok(None);
        }
        let Some(reference) = ShellVariableReference::parse(token)? else {
            return Ok(None);
        };
        ensure!(
            reference
                .selectors
                .iter()
                .all(|selector| matches!(selector, ShellSelector::Field(_))),
            "workspace variable binding {token:?} cannot invoke methods inside a row command argument"
        );
        Ok(Some(reference))
    }

    pub(crate) fn is_argument_binding(token: &str) -> Result<bool> {
        Ok(ShellRowReference::parse(token)?.is_some()
            || Self::parse_workspace_reference(token)?.is_some())
    }

    pub(crate) fn requires_row(&self) -> Result<bool> {
        if self.provider.is_some() || !self.splats.is_empty() || self.needs_text {
            return Ok(true);
        }
        for argument in &self.arguments {
            let value = argument
                .split_once('=')
                .map_or(argument.as_str(), |(_, v)| v);
            if Self::is_argument_binding(value)? {
                return Ok(true);
            }
        }
        Ok(false)
    }

    /// Check the parts of a dynamic invocation that do not depend on its values.
    pub(crate) fn bound_shape(
        &self,
        input: PipelineInput,
        scope: ShellRowShapeScope<'_>,
        standalone: bool,
    ) -> Result<PipelineInput> {
        if self.needs_text
            && let Some(source) = input.into_known_shape()
        {
            ensure!(
                source
                    .source_shape()
                    .and_then(ShellPipelineShape::innermost)
                    .is_some_and(|item| item.is_type::<String>() || item.is_type::<Value>()),
                "pipeline input must have type String"
            );
        }
        let mut output = self.output_shape;
        for word in &self.arguments {
            let value = word
                .split_once('=')
                .map_or(word.as_str(), |(_, value)| value);
            if let Some(reference) = ShellRowReference::from_atom(value) {
                if !reference.is_static_scalar(scope)? {
                    output = None;
                }
            } else if let Some(reference) = Self::parse_workspace_reference(value)?
                && crate::notebook_preflight::active()
            {
                let variable_shape = crate::notebook_preflight::lookup(reference.name)?;
                if !Self::workspace_variable_is_static_scalar(value, &reference, variable_shape)? {
                    output = None;
                }
            }
        }
        if standalone
            && self.needs_text
            && self.command.is_some()
            && output.is_some_and(|shape| shape.is_type::<String>())
        {
            // Only a standalone legacy text command wraps a successful row.
            output = Some(std::result::Result::<String, String>::SHAPE);
        }
        Ok(PipelineInput::from_output_shape(
            output.map(ShellPipelineShape::reflected),
        ))
    }

    fn workspace_variable_is_static_scalar(
        description: &str,
        reference: &ShellVariableReference<'_>,
        variable_shape: Option<ShellPipelineShape>,
    ) -> Result<bool> {
        let Some(variable_shape) = variable_shape else {
            return Ok(false);
        };
        let Some(mut shape) = variable_shape.source_shape() else {
            return Ok(false);
        };
        for selector in &reference.selectors {
            let ShellSelector::Field(key) = selector else {
                return Ok(false);
            };
            let Some(container) = ShellPipelineShape::innermost(shape) else {
                return Ok(false);
            };
            if shape.has_any_proxy()
                || container.has_any_proxy()
                || matches!(
                    container.def,
                    Def::DynamicValue(_) | Def::Map(_) | Def::Option(_) | Def::Result(_)
                )
            {
                return Ok(false);
            }
            if let Some(item) = ShellPipelineShape::item(container) {
                ensure!(
                    key.parse::<usize>().is_ok(),
                    "expected a list index in {description} before {key:?}"
                );
                shape = item;
            } else if matches!(
                container.ty,
                Type::User(UserType::Struct(_) | UserType::Enum(_))
            ) {
                if SelectCommand::selectable_fields(container).any(Field::is_flattened) {
                    return Ok(false);
                }
                let field = SelectCommand::selectable_fields(container)
                    .find(|field| field.effective_name() == *key)
                    .ok_or_else(|| {
                        eyre!(
                            "{description} has no selectable field {key:?} on {}",
                            container.type_name()
                        )
                    })?;
                shape = field.shape();
            } else {
                bail!(
                    "cannot select {key:?} in {description} from {}",
                    container.type_name()
                );
            }
        }
        ShellRowReference::check_static_scalar_shape(shape, description)
    }

    fn resolve_workspace_scalar(
        reference: &ShellVariableReference<'_>,
        variables: Option<&ShellVariables>,
        provenance: &mut ValueProvenance,
    ) -> Result<String> {
        let output = variables
            .and_then(|vars| vars.get(reference.name))
            .ok_or_else(|| eyre!("variable {:?} is not set", reference.name))?;
        *provenance = provenance.join(output.provenance());
        let mut current = output
            .peek_facet()
            .ok_or_else(|| eyre!("variable {:?} has no structured value", reference.name))?;
        for selector in &reference.selectors {
            let ShellSelector::Field(key) = selector else {
                bail!("unsupported selector on variable {:?}", reference.name);
            };
            let mut container = current.innermost_peek();
            while let Ok(option) = container.into_option() {
                container = option
                    .value()
                    .ok_or_else(|| eyre!("cannot select {key:?} through None"))?
                    .innermost_peek();
            }
            current = if let Some(list) = ShellListView::new(container) {
                let index = key.parse::<usize>().wrap_err_with(|| {
                    format!(
                        "expected list index {key:?} on variable {:?}",
                        reference.name
                    )
                })?;
                list.get(index).ok_or_else(|| {
                    eyre!(
                        "list index {index} is out of range for variable {:?}",
                        reference.name
                    )
                })?
            } else {
                SelectCommand::named_field(container, key).ok_or_else(|| {
                    eyre!(
                        "variable {:?} has no selectable field {key:?}",
                        reference.name
                    )
                })?
            };
        }
        let value = Self::peek_to_scalar_value(current)?;
        ShellRowValueExpression::scalar_argument(&value)
    }

    fn peek_to_scalar_value(peek: Peek<'_, 'static>) -> Result<Value> {
        let inner = peek.innermost_peek();
        if let Ok(value) = inner.get::<Value>() {
            return Ok(value.clone());
        }
        peek_to_value(peek).wrap_err("converting workspace variable to command argument")
    }

    pub(crate) fn bind(
        &self,
        scope: ShellRowScope<'_>,
        variables: Option<&ShellVariables>,
        tokens: &mut Vec<ShellToken>,
        provenance: &mut ValueProvenance,
    ) -> Result<()> {
        let mut splatted = Vec::new();
        let mut used = BTreeSet::new();
        for reference in &self.splats {
            let command = self
                .command
                .ok_or_else(|| eyre!("splat needs a fixed shell command"))?;
            for argument in ShellSplat::bind(reference.resolve_reflected(scope)?, command)
                .wrap_err_with(|| format!("binding splat @{}", reference.description()))?
            {
                let (flag, _) = argument
                    .split_once('=')
                    .ok_or_else(|| eyre!("splat produced an invalid named argument"))?;
                let name = flag.trim_start_matches('-');
                ensure!(
                    !self.explicit_flags.contains(name) && used.insert(name.to_owned()),
                    "splat supplies {flag} more than once in {}",
                    command.name,
                );
                splatted.push(ShellToken::Literal(argument));
            }
        }

        let mut flags = true;
        for argument in &self.arguments {
            let bound = if flags
                && let Some((flag, value)) = argument.split_once('=')
                && let Some(reference) = ShellRowReference::parse(value)?
            {
                let value = ShellRowValueExpression::scalar_argument(reference.resolve(scope)?)?;
                format!("{flag}={value}")
            } else if flags
                && let Some((flag, value)) = argument.split_once('=')
                && let Some(reference) = Self::parse_workspace_reference(value)?
            {
                let value = Self::resolve_workspace_scalar(&reference, variables, provenance)?;
                format!("{flag}={value}")
            } else if let Some(reference) = ShellRowReference::parse(argument)? {
                let value = ShellRowValueExpression::scalar_argument(reference.resolve(scope)?)?;
                ensure!(
                    !flags || !value.starts_with('-'),
                    "place -- before a positional row binding whose value begins with '-'"
                );
                value
            } else if let Some(reference) = Self::parse_workspace_reference(argument)? {
                let value = Self::resolve_workspace_scalar(&reference, variables, provenance)?;
                ensure!(
                    !flags || !value.starts_with('-'),
                    "place -- before a positional variable binding whose value begins with '-'"
                );
                value
            } else {
                if argument == "--" && flags {
                    tokens.append(&mut splatted);
                    flags = false;
                }
                argument.clone()
            };
            tokens.push(ShellToken::Literal(bound));
        }
        tokens.append(&mut splatted);
        Ok(())
    }
}
