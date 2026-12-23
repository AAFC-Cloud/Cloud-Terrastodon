use crate::PipelineInput;
use crate::PipelineStagePlan;
use crate::ShellPipelineShape;
use crate::shell_list_view::ShellListView;
use cloud_terrastodon_app::CliOutput;
use eyre::Result;
use eyre::WrapErr;
use eyre::bail;
use eyre::ensure;
use eyre::eyre;
use facet::Def;
use facet::Facet;
use facet::Shape;
use facet::StructKind;
use facet::Type;
use facet::UserType;
use facet_reflect::HasFields;
use facet_reflect::Peek;
use facet_value::VArray;
use facet_value::VObject;
use facet_value::Value;
use facet_value::peek_to_value;
use teamy_cancellation::CancellationScope;

/// Select one payload layer. Try can fail the reader, filters can omit an item.
#[derive(Clone, Copy)]
pub(crate) enum ResultProjection<'a> {
    Try,
    Healthy,
    Match(&'a str),
}

impl ResultProjection<'_> {
    pub(crate) fn plan(self, input: PipelineInput) -> Result<PipelineStagePlan> {
        ensure!(input.is_present(), "expected input from a previous command");
        let output_shape = match input.into_known_shape() {
            Some(ShellPipelineShape::Foreign(shape)) => {
                Some(ShellPipelineShape::Foreign(shape.project_variant(self)?))
            }
            Some(ShellPipelineShape::Projection { .. }) => {
                bail!("expected a variant or boolean, got a record");
            }
            Some(ShellPipelineShape::List(item)) => self.reflected_shape(item, true)?,
            Some(shape) => {
                let input = match shape {
                    ShellPipelineShape::Reflected {
                        value,
                        pipeline_rows,
                    } => pipeline_rows.unwrap_or(value),
                    ShellPipelineShape::Serialized(value) => value,
                    _ => return Err(eyre!("unsupported projection input")),
                };
                let container = ShellPipelineShape::innermost(input)
                    .ok_or_else(|| eyre!("cannot resolve the input type"))?;
                let item = ShellPipelineShape::item(container);
                self.reflected_shape(item.unwrap_or(container), item.is_some())?
            }
            None => None,
        };
        Ok(PipelineStagePlan::Invoke { output_shape })
    }

    fn reflected_shape(
        self,
        item: &'static Shape,
        list: bool,
    ) -> Result<Option<ShellPipelineShape>> {
        let item = ShellPipelineShape::innermost(item)
            .ok_or_else(|| eyre!("cannot resolve the item type"))?;
        let output = match item.def {
            Def::DynamicValue(_) => return Ok(None),
            Def::Result(result) => match self {
                Self::Match(name) if name.eq_ignore_ascii_case("Err") => result.e(),
                Self::Match(name) if !name.eq_ignore_ascii_case("Ok") => {
                    bail!("expected Ok or Err, got {name}");
                }
                _ => result.t(),
            },
            Def::Option(option) => {
                if let Self::Match(name) = self {
                    ensure!(
                        name.eq_ignore_ascii_case("Some"),
                        "Option only carries a payload in Some"
                    );
                }
                option.t()
            }
            _ if matches!(self, Self::Healthy) && item.is_type::<bool>() => item,
            _ => {
                let Self::Match(name) = self else {
                    bail!("{}", self.invalid_type());
                };
                let Type::User(UserType::Enum(enumeration)) = item.ty else {
                    bail!("expected an enum, got {}", item.type_name());
                };
                let variant = enumeration
                    .variants
                    .iter()
                    .find(|variant| {
                        variant.name.eq_ignore_ascii_case(name)
                            || variant.effective_name().eq_ignore_ascii_case(name)
                    })
                    .ok_or_else(|| eyre!("{} has no variant {name}", item.type_name()))?;
                match variant.data.fields {
                    [] => <()>::SHAPE,
                    [field] => {
                        ensure!(
                            !field.is_sensitive() && !field.should_skip_serializing_unconditional(),
                            "the variant payload is private"
                        );
                        field.shape()
                    }
                    fields if variant.data.kind == StructKind::Struct => {
                        let projected = fields
                            .iter()
                            .filter(|field| {
                                !field.is_sensitive()
                                    && !field.should_skip_serializing_unconditional()
                            })
                            .map(|field| (field.effective_name().to_owned(), field.shape()))
                            .collect();
                        return Ok(Some(ShellPipelineShape::Projection {
                            fields: projected,
                            list: true,
                        }));
                    }
                    _ => return Ok(None),
                }
            }
        };
        Ok(Some(if list || !matches!(self, Self::Try) {
            ShellPipelineShape::List(output)
        } else {
            ShellPipelineShape::reflected(output)
        }))
    }

    pub(crate) fn invalid_type(self) -> &'static str {
        match self {
            Self::Try => "try requires Result or Option",
            Self::Healthy => "where without a predicate requires Result, Option or bool",
            Self::Match(_) => "match requires a variant with one payload",
        }
    }

    pub(crate) fn invoke(
        self,
        input: Option<CliOutput>,
        scope: &CancellationScope,
    ) -> Result<CliOutput> {
        let input = input.ok_or_else(|| eyre!("expected a previous command"))?;
        let source = input
            .peek_facet_rows()
            .ok_or_else(|| eyre!("expected a structured value"))?;
        if matches!(self, Self::Try) && ShellListView::new(source).is_none() {
            // A scalar success is still its original typed value, including newtypes.
            let payload = self
                .payload(source)?
                .ok_or_else(|| eyre!("missing try payload"))?;
            if let Ok(value) = payload.get::<Value>()
                && let Some(text) = value.as_string()
            {
                let text = text.as_str().to_owned();
                return input.project_facet_rows(|_| Ok(text));
            }
            return input.view_facet_rows(|source| Self::Try.payload(source).ok().flatten());
        }
        input.project_facet_rows(|source| {
            let Some(rows) = ShellListView::new(source) else {
                return Ok(self.apply(source)?.into_iter().collect::<Vec<_>>());
            };
            let mut output = Vec::new();
            for (index, row) in rows.iter().enumerate() {
                scope.bail_if_cancelled()?;
                if let Some(item) = self
                    .apply(row?)
                    .wrap_err_with(|| format!("projecting row {}", index + 1))?
                {
                    output.push(item);
                }
            }
            Ok(output)
        })
    }

    pub(crate) fn apply(self, item: Peek<'_, 'static>) -> Result<Option<Value>> {
        if let Self::Match(name) = self {
            let inner = item.innermost_peek();
            if inner.into_result().is_err()
                && inner.into_option().is_err()
                && inner.get::<Value>().is_err()
                && let Ok(enumeration) = inner.into_enum()
            {
                let variant = enumeration.active_variant()?;
                if !(variant.name.eq_ignore_ascii_case(name)
                    || variant.effective_name().eq_ignore_ascii_case(name))
                {
                    return Ok(None);
                }
                return match variant.data.fields {
                    [] => Ok(Some(Value::NULL)),
                    [field] => {
                        ensure!(
                            !field.is_sensitive() && !field.should_skip_serializing_unconditional(),
                            "the variant payload is private"
                        );
                        let payload = enumeration
                            .field(0)?
                            .ok_or_else(|| eyre!("missing variant payload"))?;
                        Ok(Some(Self::materialize(payload)?))
                    }
                    _ if variant.data.kind == StructKind::Struct => {
                        let mut object = VObject::new();
                        for (field, child) in enumeration.fields() {
                            if !field.is_sensitive()
                                && !field.should_skip_serializing_unconditional()
                            {
                                object.insert(field.effective_name(), Self::materialize(child)?);
                            }
                        }
                        Ok(Some(object.into()))
                    }
                    _ => {
                        let mut items = VArray::new();
                        for (field, child) in enumeration.fields() {
                            if !field.is_sensitive()
                                && !field.should_skip_serializing_unconditional()
                            {
                                items.push(Self::materialize(child)?);
                            }
                        }
                        Ok(Some(items.into()))
                    }
                };
            }
        }
        self.payload(item)?.map(Self::materialize).transpose()
    }

    /// Extract a single matched payload as a typed [`CliOutput`] view when possible,
    /// or `Ok(None)` when the single enum value does not match this variant.
    pub(crate) fn match_single(name: &str, input: &CliOutput) -> Result<Option<CliOutput>> {
        let Some(source) = input.peek_facet_rows() else {
            bail!("expected a structured value");
        };
        let inner = source.innermost_peek();
        if let Ok(enumeration) = inner.into_enum() {
            let variant = enumeration.active_variant()?;
            if !(variant.name.eq_ignore_ascii_case(name)
                || variant.effective_name().eq_ignore_ascii_case(name))
            {
                return Ok(None);
            }
            if let [field] = variant.data.fields {
                ensure!(
                    !field.is_sensitive() && !field.should_skip_serializing_unconditional(),
                    "the variant payload is private"
                );
                let expected = name.to_owned();
                let view = input.clone_value().view_facet_rows(move |source| {
                    let enumeration = source.innermost_peek().into_enum().ok()?;
                    let variant = enumeration.active_variant().ok()?;
                    if variant.name.eq_ignore_ascii_case(&expected)
                        || variant.effective_name().eq_ignore_ascii_case(&expected)
                    {
                        enumeration.field(0).ok().flatten()
                    } else {
                        None
                    }
                })?;
                return Ok(Some(view));
            }
        }
        match ResultProjection::Match(name).apply(source)? {
            Some(value) => Ok(Some(input.clone_value().project_facet_rows(|_| Ok(value))?)),
            None => Ok(None),
        }
    }

    // Preserve nested wrappers explicitly. Ordinary JSON erases Some(T) and
    // makes it indistinguishable from T when a second stage reads the payload.
    pub(crate) fn materialize(item: Peek<'_, 'static>) -> Result<Value> {
        if let Ok(value) = item.get::<Value>() {
            return Ok(value.clone());
        }
        let (tag, payload) = if let Ok(option) = item.into_option() {
            match option.value() {
                Some(value) => ("Some", Some(value)),
                None => ("None", None),
            }
        } else if let Ok(result) = item.into_result() {
            match result.ok() {
                Some(value) => ("Ok", Some(value)),
                None => ("Err", result.err()),
            }
        } else {
            return peek_to_value(item).wrap_err("projecting the variant payload");
        };
        let mut object = VObject::new();
        object.insert(
            tag,
            payload
                .map(Self::materialize)
                .transpose()?
                .unwrap_or_default(),
        );
        Ok(object.into())
    }

    fn payload<'v>(self, item: Peek<'v, 'static>) -> Result<Option<Peek<'v, 'static>>> {
        let item = item.innermost_peek();
        if let Ok(result) = item.into_result() {
            return if let Some(ok) = result.ok() {
                self.tagged("Ok", ok)
            } else {
                self.tagged(
                    "Err",
                    result.err().ok_or_else(|| eyre!("missing Err payload"))?,
                )
            };
        }
        if let Ok(option) = item.into_option() {
            return match option.value() {
                Some(payload) => self.tagged("Some", payload),
                None => self.tagged("None", item),
            };
        }
        if let Ok(value) = item.get::<Value>() {
            if let Some(boolean) = value.as_bool() {
                ensure!(matches!(self, Self::Healthy), "{}", self.invalid_type());
                return Ok(boolean.then_some(item));
            }
            let object = value
                .as_object()
                .ok_or_else(|| eyre!("{}", self.invalid_type()))?;
            ensure!(object.len() == 1, "{}", self.invalid_type());
            let (tag, payload) = object
                .iter()
                .next()
                .ok_or_else(|| eyre!("missing variant"))?;
            return self.tagged(tag.as_str(), Peek::new(payload));
        }
        if let Ok(boolean) = item.get::<bool>() {
            ensure!(matches!(self, Self::Healthy), "{}", self.invalid_type());
            return Ok(boolean.then_some(item));
        }
        let Self::Match(name) = self else {
            bail!("{}", self.invalid_type());
        };
        let enumeration = item.into_enum().wrap_err("match requires an enum")?;
        let variant = enumeration.active_variant()?;
        if !(variant.name.eq_ignore_ascii_case(name)
            || variant.effective_name().eq_ignore_ascii_case(name))
        {
            return Ok(None);
        }
        let [field] = variant.data.fields else {
            bail!("match requires one payload field on {name}");
        };
        ensure!(
            !field.is_sensitive() && !field.should_skip_serializing_unconditional(),
            "the variant payload is private"
        );
        Ok(Some(
            enumeration
                .field(0)?
                .ok_or_else(|| eyre!("missing variant payload"))?,
        ))
    }

    fn tagged<'v>(
        self,
        tag: &str,
        payload: Peek<'v, 'static>,
    ) -> Result<Option<Peek<'v, 'static>>> {
        match (self, tag) {
            (Self::Match(name), "None") if name.eq_ignore_ascii_case("None") => {
                bail!("Option only carries a payload in Some");
            }
            (Self::Match(name), _) => Ok(name.eq_ignore_ascii_case(tag).then_some(payload)),
            (_, "Ok" | "Some") => Ok(Some(payload)),
            (Self::Healthy, "Err" | "None") => Ok(None),
            (Self::Try, "Err") => {
                let error = Self::materialize(payload)?;
                let message = match error.as_string() {
                    Some(text) => text.as_str().to_owned(),
                    None => facet_json::to_string(&error)?,
                };
                bail!("try encountered Err({message})");
            }
            (Self::Try, "None") => Err(eyre!("try encountered None")),
            _ => Err(eyre!("{}", self.invalid_type())),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::CloudTerrastodonShellExpression;
    use facet::Facet;
    use teamy_cancellation::CancellationToken;

    #[test]
    fn stream_result_commands_are_registered() -> Result<()> {
        for stage in [
            "try",
            "unwrap",
            "?",
            "where",
            "match Err",
            "where-variant Ok",
        ] {
            let stages = format!("$results | {stage}")
                .parse::<CloudTerrastodonShellExpression>()?
                .review_read_only()?;
            assert!(!stages.is_empty());
        }
        Ok(())
    }

    #[test]
    fn stream_result_projection_distinguishes_errors_from_termination() -> Result<()> {
        CancellationToken::new().with_scope(|scope| {
            let source = CliOutput::facet(vec![Ok(1u32), Err("broken".to_owned()), Ok(3)]);
            let successes = ResultProjection::Healthy.invoke(Some(source.clone_value()), &scope)?;
            assert_eq!(
                successes.peek_facet().unwrap().get::<Vec<Value>>()?,
                &[Value::from(1u32), Value::from(3u32)]
            );
            let errors =
                ResultProjection::Match("Err").invoke(Some(source.clone_value()), &scope)?;
            assert_eq!(
                errors.peek_facet().unwrap().get::<Vec<Value>>()?,
                &[Value::from("broken")]
            );
            let error = ResultProjection::Try
                .invoke(Some(source), &scope)
                .err()
                .unwrap();
            assert!(format!("{error:#}").contains("broken"));
            Ok(())
        })
    }

    #[test]
    fn stream_result_projection_unwraps_exactly_one_layer() -> Result<()> {
        type Nested = std::result::Result<Option<u32>, String>;
        let input = PipelineInput::KnownShape(ShellPipelineShape::reflected(Vec::<Nested>::SHAPE));
        assert!(matches!(ResultProjection::Try.plan(input)?,
            PipelineStagePlan::Invoke { output_shape: Some(ShellPipelineShape::List(item)) }
            if item.is_type::<Option<u32>>()));
        let first = ResultProjection::Try
            .apply(Peek::new(&Nested::Ok(Some(7))))?
            .unwrap();
        let missing = ResultProjection::Try
            .apply(Peek::new(&Nested::Ok(None)))?
            .unwrap();
        assert_eq!(
            ResultProjection::Try.apply(Peek::new(&first))?,
            Some(Value::from(7u32))
        );
        assert!(ResultProjection::Try.apply(Peek::new(&missing)).is_err());
        assert_eq!(ResultProjection::Healthy.apply(Peek::new(&missing))?, None);
        Ok(())
    }

    #[test]
    fn stream_bodyless_where_never_tests_string_truthiness() -> Result<()> {
        assert!(
            ResultProjection::Healthy
                .apply(Peek::new(&Value::from("true")))
                .is_err()
        );
        assert!(
            ResultProjection::Healthy
                .plan(PipelineInput::KnownShape(ShellPipelineShape::reflected(
                    String::SHAPE
                )))
                .is_err()
        );
        assert_eq!(
            ResultProjection::Healthy.apply(Peek::new(&true))?,
            Some(Value::from(true))
        );
        assert_eq!(ResultProjection::Healthy.apply(Peek::new(&false))?, None);
        Ok(())
    }

    #[test]
    fn match_projects_unit_newtype_struct_and_tuple_enum_variants() -> Result<()> {
        #[derive(Facet)]
        #[repr(u8)]
        #[allow(dead_code)]
        enum Event {
            Ping,
            Label(String),
            Created { id: u32, name: String },
            Pair(u32, bool),
        }

        CancellationToken::new().with_scope(|scope| {
            let events = CliOutput::facet(vec![
                Event::Ping,
                Event::Label("hi".to_owned()),
                Event::Created {
                    id: 9,
                    name: "alpha".to_owned(),
                },
                Event::Pair(4, true),
            ]);
            let pings =
                ResultProjection::Match("Ping").invoke(Some(events.clone_value()), &scope)?;
            assert_eq!(pings.peek_facet().unwrap().get::<Vec<Value>>()?.len(), 1);
            let labels =
                ResultProjection::Match("Label").invoke(Some(events.clone_value()), &scope)?;
            assert_eq!(
                labels.peek_facet().unwrap().get::<Vec<Value>>()?,
                &[Value::from("hi")]
            );
            let created =
                ResultProjection::Match("Created").invoke(Some(events.clone_value()), &scope)?;
            let created_rows = created.peek_facet().unwrap().get::<Vec<Value>>()?;
            assert_eq!(created_rows.len(), 1);
            assert_eq!(
                created_rows[0].as_object().unwrap().get("name"),
                Some(&Value::from("alpha"))
            );
            let pairs = ResultProjection::Match("Pair").invoke(Some(events), &scope)?;
            assert_eq!(
                pairs.peek_facet().unwrap().get::<Vec<Value>>()?[0]
                    .as_array()
                    .unwrap()
                    .len(),
                2
            );
            assert!(matches!(
                ResultProjection::Match("Created").plan(PipelineInput::KnownShape(
                    ShellPipelineShape::reflected(Vec::<Event>::SHAPE)
                ))?,
                PipelineStagePlan::Invoke {
                    output_shape: Some(ShellPipelineShape::Projection { ref fields, list: true })
                } if fields.iter().any(|(name, _)| name == "name")
            ));
            Ok(())
        })
    }
}
