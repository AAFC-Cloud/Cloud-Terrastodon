use crate::RuleEvaluationContext;
use crate::SelectCommand;
use crate::ShellPipelineShape;
use crate::shell_list_view::ShellListView;
use crate::shell_selector::ShellSelector;
use crate::shell_selector::ShellSelector::Call;
use crate::shell_selector::ShellSelector::Field;
use crate::shell_variable_reference::ShellVariableReference;
use cloud_terrastodon_execution::AuthorizationDecisionRequest;
use cloud_terrastodon_registry::PureFunction;
use eyre::Result;
use eyre::ensure;
use eyre::eyre;
use facet::Def;
use facet::Facet;
use facet::Shape;
use facet_reflect::Peek;
use facet_value::Value;
use facet_value::peek_to_value;

/// A request comparison needs to distinguish a missing path from a present
/// null. Keep the receiver typed until reaching the operand of `is`.
pub(crate) enum RuleRequestPath<'a> {
    Request(Vec<ShellSelector<'a>>),
    LegacyChatAccess,
}

impl<'a> RuleRequestPath<'a> {
    pub(crate) fn parse(source: &'a str) -> Result<Self> {
        let reference = ShellVariableReference::parse(source)?
            .ok_or_else(|| eyre!("Expected a request path"))?;
        ensure!(reference.name == "request", "Expected a request path");
        Ok(Self::legacy(&reference.selectors).unwrap_or(Self::Request(reference.selectors)))
    }

    /// Migrate the old rule spellings at the syntax boundary. These aliases
    /// never provide values or types. New registrations require explicit calls.
    pub(crate) fn legacy(path: &[ShellSelector<'a>]) -> Option<Self> {
        let mut steps = match path {
            [Field("chat_access_granted")] => return Some(Self::LegacyChatAccess),
            [
                Field(name @ ("read_only" | "account_selectors" | "tenant_selectors")),
                ..,
            ] => vec![Call(name)],
            [Field("caller"), Field("chat_id")] => {
                return Some(Self::Request(vec![
                    Call("effective_caller"),
                    Call("chat_id"),
                ]));
            }
            [Field("caller")] => vec![Call("effective_caller")],
            [Field("arguments"), ..] => vec![Field("canonical_arguments"), Field("value")],
            [Field("canonical_arguments"), Field(key), ..] if *key != "value" => {
                vec![Field("canonical_arguments"), Field("value")]
            }
            _ => return None,
        };
        steps.extend_from_slice(&path[1..]);
        Some(Self::Request(steps))
    }

    pub(crate) fn shape(&self) -> Result<&'static Shape> {
        let Self::Request(steps) = self else {
            return Ok(bool::SHAPE);
        };
        let mut shape = AuthorizationDecisionRequest::SHAPE;
        for step in steps {
            shape = match *step {
                Call(name) => PureFunction::resolve_method(shape, name)?.output_shape,
                Field(key) => Self::field_shape(shape, key)?,
            };
        }
        Ok(shape)
    }

    fn field_shape(mut shape: &'static Shape, key: &str) -> Result<&'static Shape> {
        ensure!(!key.is_empty(), "Expected a field name in the request path");
        loop {
            shape = ShellPipelineShape::innermost(shape)
                .ok_or_else(|| eyre!("Recursive request shape"))?;
            match shape.def {
                Def::Option(option) => shape = option.t(),
                Def::DynamicValue(_) => return Ok(shape),
                Def::Map(map) => return Ok(map.v()),
                _ => break,
            }
        }
        if let Some(item) = ShellPipelineShape::item(shape) {
            ensure!(
                key.parse::<usize>().is_ok(),
                "Expected a list index on {shape}, got {key:?}"
            );
            return Ok(item);
        }
        SelectCommand::selectable_fields(shape)
            .find(|field| field.effective_name() == key)
            .map(|field| field.shape())
            .ok_or_else(|| eyre!("Unknown request field {key:?} on {shape}"))
    }

    pub(crate) fn resolve(&self, context: &RuleEvaluationContext) -> Result<Option<Value>> {
        match self {
            Self::LegacyChatAccess => Ok(Some(Value::from(context.has_chat_access()))),
            Self::Request(steps) => Self::read(Peek::new(&context.request), steps),
        }
    }

    /// Resolve the active enum variant's name and effective name at this path,
    /// supporting unit, tuple, and struct enum variants alike.
    pub(crate) fn resolve_variant_name(
        &self,
        context: &RuleEvaluationContext,
    ) -> Result<Option<(String, String)>> {
        let Self::Request(steps) = self else {
            return Ok(None);
        };
        Self::read_variant(Peek::new(&context.request), steps)
    }

    fn read_variant(
        mut value: Peek<'_, 'static>,
        steps: &[ShellSelector<'_>],
    ) -> Result<Option<(String, String)>> {
        for (index, step) in steps.iter().enumerate() {
            let key = match *step {
                Call(name) => {
                    let function = PureFunction::resolve_method(value.shape(), name)?;
                    let result = function.invoke_reflected(value)?;
                    let output = result.peek();
                    if output
                        .into_option()
                        .is_ok_and(|optional| optional.value().is_none())
                    {
                        return Ok(None);
                    }
                    return Self::read_variant(output, &steps[index + 1..]);
                }
                Field(key) => key,
            };
            value = value.innermost_peek();
            while let Ok(optional) = value.into_option() {
                let Some(inner) = optional.value() else {
                    return Ok(None);
                };
                value = inner.innermost_peek();
            }
            let next =
                if let Some(list) = ShellListView::new(value) {
                    list.get(key.parse::<usize>()?)
                } else if let Ok(map) = value.into_map() {
                    map.iter()
                        .find(|(k, _)| k.innermost_peek().as_str() == Some(key))
                        .map(|(_, item)| item)
                } else if let Ok(dynamic) = value.get::<Value>() {
                    ensure!(
                        dynamic.is_null() || dynamic.as_object().is_some(),
                        "Cannot descend through scalar at {key}"
                    );
                    SelectCommand::named_field(value, key)
                } else {
                    Some(SelectCommand::named_field(value, key).ok_or_else(|| {
                        eyre!("Unknown request field {key:?} on {}", value.shape())
                    })?)
                };
            let Some(child) = next else { return Ok(None) };
            value = child;
        }
        value = value.innermost_peek();
        while let Ok(optional) = value.into_option() {
            let Some(inner) = optional.value() else {
                return Ok(None);
            };
            value = inner.innermost_peek();
        }
        if let Ok(enumeration) = value.into_enum() {
            let variant = enumeration.active_variant()?;
            return Ok(Some((
                variant.name.to_owned(),
                variant.effective_name().to_owned(),
            )));
        }
        if let Ok(dynamic) = value.get::<Value>() {
            if let Some(text) = dynamic.as_string() {
                let name = text.as_str().to_owned();
                return Ok(Some((name.clone(), name)));
            }
            if let Some(object) = dynamic.as_object()
                && object.len() == 1
                && let Some((key, _)) = object.iter().next()
            {
                let name = key.as_str().to_owned();
                return Ok(Some((name.clone(), name)));
            }
        }
        Ok(None)
    }

    fn read(mut value: Peek<'_, 'static>, steps: &[ShellSelector<'_>]) -> Result<Option<Value>> {
        for (index, step) in steps.iter().enumerate() {
            let key = match *step {
                Call(name) => {
                    let function = PureFunction::resolve_method(value.shape(), name)?;
                    let result = function.invoke_reflected(value)?;
                    let output = result.peek();
                    // A missing authenticated identity cannot match another missing value.
                    if output
                        .into_option()
                        .is_ok_and(|optional| optional.value().is_none())
                    {
                        return Ok(None);
                    }
                    return Self::read(output, &steps[index + 1..]);
                }
                Field(key) => key,
            };
            value = value.innermost_peek();
            while let Ok(optional) = value.into_option() {
                let Some(inner) = optional.value() else {
                    return Ok(None);
                };
                value = inner.innermost_peek();
            }
            let next =
                if let Some(list) = ShellListView::new(value) {
                    list.get(key.parse::<usize>()?)
                } else if let Ok(map) = value.into_map() {
                    map.iter()
                        .find(|(k, _)| k.innermost_peek().as_str() == Some(key))
                        .map(|(_, item)| item)
                } else if let Ok(dynamic) = value.get::<Value>() {
                    ensure!(
                        dynamic.is_null() || dynamic.as_object().is_some(),
                        "Cannot descend through scalar at {key}"
                    );
                    SelectCommand::named_field(value, key)
                } else {
                    Some(SelectCommand::named_field(value, key).ok_or_else(|| {
                        eyre!("Unknown request field {key:?} on {}", value.shape())
                    })?)
                };
            let Some(child) = next else { return Ok(None) };
            value = child;
        }
        Ok(Some(if let Ok(dynamic) = value.get::<Value>() {
            dynamic.clone()
        } else {
            peek_to_value(value)?
        }))
    }
}
