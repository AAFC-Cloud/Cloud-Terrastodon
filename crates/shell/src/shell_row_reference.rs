use crate::SelectCommand;
use crate::shell_list_view::ShellListView;
use crate::shell_pipeline_shape::ShellPipelineShape;
use crate::shell_projection::ShellProjection;
use crate::shell_row_binding::ShellRowBinding;
use crate::shell_row_scope::ShellRowScope;
use crate::shell_row_scope::ShellRowShapeScope;
use crate::shell_row_value::ShellRowValue;
use crate::shell_row_value_expression::ShellRowValueExpression;
use cloud_terrastodon_app::CliOutput;
use eyre::Result;
use eyre::bail;
use eyre::ensure;
use eyre::eyre;
use facet::Def;
use facet::Field;
use facet::ScalarType;
use facet::Shape;
use facet::Type;
use facet::UserType;
use facet_reflect::Peek;
use facet_value::Value;

/// A reference to a scoped input or item and an optional field path.
pub(crate) struct ShellRowReference {
    binding: ShellRowBinding,
    path: String,
}

impl ShellRowReference {
    pub(crate) fn parse(token: &str) -> Result<Option<Self>> {
        // The tokenizer has already distinguished splats from quoted text.
        if token.starts_with("@$") {
            return Ok(None);
        }
        let reference = Self::from_atom(token);
        ensure!(
            reference.is_some() || !Self::starts_reference(token),
            "invalid row field binding {token:?}"
        );
        ensure!(
            reference.is_some()
                || !token
                    .match_indices('$')
                    .any(|(index, _)| Self::starts_reference(&token[index..])),
            "a row binding must occupy the entire argument value"
        );
        Ok(reference)
    }

    pub(crate) fn starts_reference(token: &str) -> bool {
        token.strip_prefix('$').is_some_and(|token| {
            token.starts_with(|character: char| character == '_' || character.is_ascii_digit())
        })
    }

    pub(crate) fn from_atom(token: &str) -> Option<Self> {
        let token = token.strip_prefix('$')?;
        let (root, path) = if let Some((root, path)) = token.split_once('.') {
            if !Self::is_field_path(path) {
                return None;
            }
            (root, path)
        } else {
            (token, "")
        };
        let binding = match root {
            "_" => ShellRowBinding::CurrentItem,
            index if index.bytes().all(|byte| byte.is_ascii_digit()) => {
                ShellRowBinding::Numbered(index.parse().ok()?)
            }
            _ => return None,
        };
        Some(Self {
            binding,
            path: path.to_owned(),
        })
    }

    pub(crate) fn from_implicit_field(path: &str) -> Option<Self> {
        Self::is_field_path(path).then(|| Self {
            binding: ShellRowBinding::CurrentItem,
            path: path.to_owned(),
        })
    }

    fn is_field_path(path: &str) -> bool {
        path.split('.').all(|field| {
            !field.is_empty()
                && field
                    .chars()
                    .all(|character| character.is_alphanumeric() || matches!(character, '-' | '_'))
        })
    }

    pub(crate) fn resolve<'value>(&self, scope: ShellRowScope<'value>) -> Result<&'value Value> {
        let value = self.scoped_value(scope)?.value();
        ShellRowValueExpression::lookup(value, self.path.split_terminator('.'))
    }

    pub(crate) fn resolve_optional<'value>(
        &self,
        scope: ShellRowScope<'value>,
    ) -> Result<Option<&'value Value>> {
        let value = self.scoped_value(scope)?.value();
        Ok(self
            .path
            .split_terminator('.')
            .try_fold(value, ShellRowValueExpression::member))
    }

    pub(crate) fn resolve_reflected<'value>(
        &self,
        scope: ShellRowScope<'value>,
    ) -> Result<Peek<'value, 'static>> {
        let row = self.scoped_value(scope)?;
        if let ShellRowValue::Reflected { source, index, .. } = row
            && let Some(projection) = source.renderer::<ShellProjection>()
            && let Some(field) = projection.field(index, &self.path)
        {
            return Ok(field);
        }
        row.peek()
            .and_then(|value| Self::reflect_path(value, &self.path))
            .ok_or_else(|| eyre!("splat {} requires a typed Facet value", self.description()))
    }

    pub(crate) fn view(&self, scope: ShellRowScope<'_>) -> Result<Option<CliOutput>> {
        let source = self.scoped_value(scope)?;
        if let ShellRowValue::Reflected { source, index, .. } = source
            && let Some(projection) = source.renderer::<ShellProjection>()
        {
            let view = if self.path.is_empty() {
                match index {
                    Some(index) => projection.row(index)?,
                    None => return Ok(Some(source.clone_value())),
                }
            } else if let Some(field) = projection.view_field(index, &self.path)? {
                field
            } else {
                return Ok(None);
            };
            return source.clone_value().project_facet_output(view).map(Some);
        }
        if self.path.is_empty()
            && let ShellRowValue::Stream { source, .. } = source
        {
            return Ok(Some(source.as_input()));
        }
        if source
            .peek()
            .and_then(|value| Self::reflect_path(value, &self.path))
            .is_none()
        {
            return Ok(None);
        }
        let path = self.path.clone();
        source.view(move |value| Self::reflect_path(value, &path))
    }

    fn reflect_path<'value>(
        mut value: Peek<'value, 'static>,
        path: &str,
    ) -> Option<Peek<'value, 'static>> {
        for key in path.split_terminator('.') {
            let mut container = value.innermost_peek();
            while let Ok(option) = container.into_option() {
                container = option.value()?.innermost_peek();
            }
            value = if let Some(list) = ShellListView::new(container) {
                list.get(key.parse().ok()?)?
            } else {
                let field = SelectCommand::selectable_fields(container.shape())
                    .find(|field| field.effective_name() == key && !field.has_any_proxy())?;
                SelectCommand::named_field(container, field.effective_name())?
            };
        }
        Some(value)
    }

    pub(crate) fn static_shape(
        &self,
        scope: ShellRowShapeScope<'_>,
    ) -> Result<Option<&'static Shape>> {
        let Some(mut shape) = self.scoped_value(scope)? else {
            return Ok(None);
        };
        for key in self.path.split_terminator('.') {
            let Some(container) = ShellPipelineShape::innermost(shape) else {
                return Ok(None);
            };
            if shape.has_any_proxy()
                || container.has_any_proxy()
                || matches!(
                    container.def,
                    Def::DynamicValue(_) | Def::Map(_) | Def::Option(_) | Def::Result(_)
                )
            {
                return Ok(None);
            }
            if let Some(item) = ShellPipelineShape::item(container) {
                ensure!(
                    key.parse::<usize>().is_ok(),
                    "expected a list index in {} before {key:?}",
                    self.description()
                );
                shape = item;
            } else if matches!(
                container.ty,
                Type::User(UserType::Struct(_) | UserType::Enum(_))
            ) {
                if SelectCommand::selectable_fields(container).any(Field::is_flattened) {
                    return Ok(None);
                }
                let field = SelectCommand::selectable_fields(container)
                    .find(|field| field.effective_name() == key)
                    .ok_or_else(|| {
                        eyre!(
                            "{} has no selectable field {key:?} on {}",
                            self.description(),
                            container.type_name()
                        )
                    })?;
                if field.has_any_proxy() {
                    return Ok(None);
                }
                shape = field.shape();
            } else {
                bail!(
                    "cannot select {key:?} in {} from {}",
                    self.description(),
                    container.type_name()
                );
            }
        }
        Ok(Some(shape))
    }

    pub(crate) fn is_static_scalar(&self, scope: ShellRowShapeScope<'_>) -> Result<bool> {
        let Some(shape) = self.static_shape(scope)? else {
            return Ok(false);
        };
        Self::check_static_scalar_shape(shape, &self.description())
    }

    pub(crate) fn check_static_scalar_shape(
        shape: &'static Shape,
        description: &str,
    ) -> Result<bool> {
        let shape = shape
            .effective_proxy(None)
            .or_else(|| shape.effective_proxy(Some("json")))
            .map_or(shape, |proxy| proxy.shape);
        let Some(shape) = ShellPipelineShape::innermost(shape) else {
            return Ok(false);
        };
        match shape.scalar_type() {
            Some(ScalarType::Unit | ScalarType::Char) => {
                bail!(
                    "a row command argument requires text, a number, or a boolean and {description} contains {}",
                    shape.type_name()
                );
            }
            Some(_) => return Ok(true),
            None => (),
        }
        ensure!(
            ShellPipelineShape::item(shape).is_none()
                && !matches!(shape.ty, Type::User(UserType::Struct(_))),
            "a row command argument requires a scalar value and {description} contains {}",
            shape.type_name()
        );
        Ok(false)
    }

    fn scoped_value<T: Copy>(&self, scope: ShellRowScope<'_, T>) -> Result<T> {
        scope.binding(self.binding).ok_or_else(|| {
            eyre!(
                "row binding {} is unavailable at this nesting level",
                self.binding
            )
        })
    }

    pub(crate) fn description(&self) -> String {
        if self.path.is_empty() {
            self.binding.to_string()
        } else {
            format!("{}.{}", self.binding, self.path)
        }
    }
}
