use crate::AgentShellCommand;
use crate::PipelineInput;
use crate::PipelinePlanner;
use crate::PipelineStagePlan;
use crate::PlannedRows;
use crate::ShellPipelineShape;
use crate::ShellVariables;
use crate::flatten_command::FlattenCommand;
use crate::shell_list_view::ShellListView;
use crate::shell_projection::ShellProjection;
use crate::shell_row_operation::ShellRowOperation;
use crate::shell_row_program::ShellRowProgram;
use crate::shell_row_selection::ShellRowSelection;
use cloud_terrastodon_app::CliOutput;
use cloud_terrastodon_execution::CloudTerrastodonExecutor;
use eyre::Result;
use eyre::WrapErr;
use eyre::bail;
use eyre::ensure;
use facet::Def;
use facet::Facet;
use facet::Field;
use facet::ScalarType;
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
use std::borrow::Cow;
use std::collections::HashSet;
use std::num::NonZeroUsize;
use teamy_cancellation::CancellationScope;

#[derive(Clone, Facet)]
pub struct SelectCommand {
    /// Fields such as `value.auth_source` or `groups[0].name`, search text, a zero-based list index, or `*`/`**` to flatten lists.
    #[facet(figue::positional, default)]
    pub fields: Vec<String>,
    /// Evaluate an expression on every row. A braced block is shorthand for this option.
    /// Use `$_` for the innermost item. Each map level binds its input and current item
    /// as a numbered pair, starting with `$0` and `$1` for the outermost map.
    #[facet(figue::named)]
    pub each: Option<String>,
    /// Evaluate row expressions concurrently. Use --no-parallel to process one row at a time.
    #[facet(figue::named, default = true)]
    pub parallel: bool,
    /// Limit the number of concurrent rows in this map. By default every row can run concurrently.
    #[facet(figue::named)]
    pub throttle_limit: Option<NonZeroUsize>,
}

impl PipelinePlanner for SelectCommand {
    fn plan(&self, input: PipelineInput) -> Result<PipelineStagePlan> {
        self.plan_projection(input, ShellRowOperation::Map)
    }
}

cloud_terrastodon_registry::register_thing!(SelectCommand);
crate::register_pipeline_planner!(SelectCommand);

impl SelectCommand {
    pub(crate) fn plan_projection(
        &self,
        input: PipelineInput,
        operation: ShellRowOperation,
    ) -> Result<PipelineStagePlan> {
        ensure!(
            input.is_present(),
            "projection requires input from a previous command"
        );
        let shape = input.into_known_shape();
        if let Some(program) = self.row_program()? {
            return Ok(PipelineStagePlan::Rows(PlannedRows::plan(
                &program, shape, None, operation,
            )?));
        }
        self.selection_text()?;
        if self.is_list_selector() {
            let output_shape = match shape {
                Some(
                    shape @ ShellPipelineShape::Projection { list: true, .. }
                    | shape @ ShellPipelineShape::List(_),
                ) if self.fields[0].parse::<usize>().is_ok() => shape.picked_item()?,
                _ => None,
            };
            return Ok(PipelineStagePlan::Invoke { output_shape });
        }
        let output_shape = match shape {
            Some(shape) => shape.selected(self)?,
            None => None,
        };
        Ok(PipelineStagePlan::Invoke { output_shape })
    }

    /// An operation whose output type depends on the source collection.
    pub(crate) fn is_list_selector(&self) -> bool {
        matches!(self.fields.as_slice(), [selector] if matches!(selector.as_str(), "*" | "**") || selector.parse::<usize>().is_ok())
    }

    pub(crate) fn selection_text(&self) -> Result<String> {
        let text = self.fields.join(" ");
        ensure!(
            !text.is_empty(),
            "select requires a field name or search text"
        );
        Ok(text)
    }

    pub(crate) fn selected_fields(&self) -> Result<Vec<String>> {
        let arguments = self.selection_text()?;
        let mut seen = HashSet::new();
        arguments
            .split(',')
            .map(|field| {
                let field = field.trim();
                ensure!(
                    !field.is_empty(),
                    "select requires a field name between commas"
                );
                ensure!(seen.insert(field), "select repeats field {field:?}");
                Ok(field.to_owned())
            })
            .collect()
    }

    pub(crate) fn row_program(&self) -> Result<Option<ShellRowProgram>> {
        self.each
            .as_ref()
            .map(|body| {
                ensure!(
                    self.fields.is_empty(),
                    "supply either a map block or field names"
                );
                body.parse()
            })
            .transpose()
    }

    pub(crate) fn row_parallelism(&self) -> Option<NonZeroUsize> {
        self.parallel
            .then(|| self.throttle_limit.unwrap_or(NonZeroUsize::MAX))
    }

    pub(crate) fn prepare(
        &self,
        executor: &CloudTerrastodonExecutor,
    ) -> Result<(&'static AgentShellCommand, String, bool)> {
        self.prepare_as(AgentShellCommand::for_args(self)?, executor)
    }

    pub(crate) fn prepare_as(
        &self,
        command: &'static AgentShellCommand,
        executor: &CloudTerrastodonExecutor,
    ) -> Result<(&'static AgentShellCommand, String, bool)> {
        if let Some(program) = self.row_program()? {
            return Ok((command, command.name.clone(), program.admit(executor)?));
        }
        let arguments = self.selection_text()?;
        Ok((command, format!("{} {arguments:?}", command.name), false))
    }

    pub(crate) async fn invoke_in(
        self,
        input: Option<CliOutput>,
        executor: &CloudTerrastodonExecutor,
        variables: Option<&ShellVariables>,
        operation: ShellRowOperation,
    ) -> Result<CliOutput> {
        match self.row_program()? {
            Some(program) => {
                operation
                    .invoke(input, program, executor, variables, self.row_parallelism())
                    .await
            }
            None => self.invoke(input, executor.cancellation()),
        }
    }

    pub(crate) fn invoke(
        self,
        input: Option<CliOutput>,
        scope: &CancellationScope,
    ) -> Result<CliOutput> {
        let Some(input) = input else {
            bail!("select requires input from a previous command");
        };
        let value = input.peek_facet();
        if let [selector] = self.fields.as_slice()
            && let Some(rows) = value.and_then(ShellListView::new)
        {
            match selector.as_str() {
                "*" => return FlattenCommand::flatten_lists(input, false, scope),
                "**" => return FlattenCommand::flatten_lists(input, true, scope),
                selector => {
                    if let Ok(index) = selector.parse::<usize>() {
                        ensure!(
                            index < rows.len(),
                            "list index {index} is out of range for {} items",
                            rows.len()
                        );
                        if input.renderer::<ShellRowSelection>().is_some() {
                            return ShellRowSelection::view(input, index);
                        }
                        if let Some(projection) = input.renderer::<ShellProjection>() {
                            let row = projection.row(index)?;
                            return input.project_facet_output(row);
                        }
                        return input
                            .view_facet(move |value| ShellListView::new(value)?.get(index));
                    }
                }
            }
        }
        if !value.is_some_and(|value| self.selects_proxy_fields(value))
            && let Some(text) = value.map(Self::as_text).transpose()?.flatten()
        {
            let needle = self.selection_text()?;
            let lineage = input.provenance().clone();
            let mut filtered = String::new();
            for line in text.split_inclusive('\n') {
                scope.bail_if_cancelled()?;
                let contents = line
                    .strip_suffix("\r\n")
                    .or_else(|| line.strip_suffix('\n'))
                    .unwrap_or(line);
                if contents.contains(&needle) {
                    filtered.push_str(line);
                }
            }
            let input = if lineage.has_hidden_content() {
                input.with_provenance(lineage.mark_hidden().mark_predicate_tainted())
            } else {
                input
            };
            return input.project_facet_with_text(
                |_| Ok(filtered),
                |text, writer, _| {
                    writer.write_all(text.as_bytes())?;
                    Ok(())
                },
            );
        }
        let fields = self.selected_fields()?;
        if let [key] = fields.as_slice()
            && let Some(projection) = input.renderer::<ShellProjection>()
            && let Some(field) = projection.view_field(None, key)?
        {
            return input.project_facet_output(field);
        }
        if let [key] = fields.as_slice()
            && let Some(value) = value.map(Peek::innermost_peek)
            && !matches!(value.shape().def, Def::DynamicValue(_))
            && value.into_list_like().is_err()
        {
            Self::field(value, key)?;
            let key = key.clone();
            return input.view_facet(move |value| Self::field(value.innermost_peek(), &key).ok());
        }
        let value = value
            .ok_or_else(|| eyre::eyre!("select requires structured input"))?
            .innermost_peek();
        let selected = if let Ok(rows) = value.into_list_like() {
            Self::select_rows(rows.iter(), &fields, scope)?
        } else if let Ok(value) = value.get::<Value>()
            && let Some(rows) = value.as_array()
        {
            Self::select_rows(rows.iter().map(Peek::new), &fields, scope)?
        } else {
            Self::select_record(value, &fields)?
        };
        if input.live_handle().is_none()
            && let Some(shape) = ShellPipelineShape::from_output(&input)
            && let Some(
                shape @ (ShellPipelineShape::Projection { .. } | ShellPipelineShape::List(_)),
            ) = shape.selected(&self)?
        {
            return ShellProjection::project(input, selected, shape, &fields);
        }
        input.project_facet_output(CliOutput::facet(selected))
    }

    fn selects_proxy_fields(&self, value: Peek<'_, 'static>) -> bool {
        let shape = value.innermost_peek().shape();
        // Named fields of a typed record take precedence over its text proxy.
        // Tuple newtypes still support searching their text representation.
        shape.has_any_proxy()
            && matches!(shape.ty, Type::User(UserType::Struct(record)) if record.kind == StructKind::Struct)
            && self.selected_fields().is_ok_and(|fields| {
                fields.iter().any(|selector| {
                    let name = selector.split(['.', '[']).next().unwrap_or(selector);
                    Self::selectable_fields(shape).any(|field| {
                        field.effective_name() == selector || field.effective_name() == name
                    })
                })
            })
    }

    fn as_text<'value>(value: Peek<'value, 'static>) -> Result<Option<Cow<'value, str>>> {
        let inner = value.innermost_peek();
        if let Some(text) = inner
            .as_str()
            .or_else(|| inner.into_dynamic_value().ok()?.as_str())
        {
            return Ok(Some(Cow::Borrowed(text)));
        }
        // A projected ID can retain its Facet type and still be filtered by
        // the text that its JSON proxy produces.
        if value
            .shape()
            .effective_proxy(Some("json"))
            .is_some_and(|proxy| {
                matches!(
                    proxy.shape.scalar_type(),
                    Some(ScalarType::Str | ScalarType::String | ScalarType::CowStr)
                )
            })
            && let Some(proxy) = value.custom_serialization_from_shape_with_format(Some("json"))?
        {
            return Ok(
                proxy.with_peek(|value| value.as_str().map(|text| Cow::Owned(text.to_owned())))
            );
        }
        Ok(None)
    }

    fn select_rows<'a>(
        rows: impl Iterator<Item = Peek<'a, 'static>>,
        fields: &[String],
        scope: &CancellationScope,
    ) -> Result<Value> {
        rows.map(|row| {
            scope.bail_if_cancelled()?;
            Self::select_record(row.innermost_peek(), fields)
        })
        .collect::<Result<VArray>>()
        .map(Value::from)
    }

    fn select_record(value: Peek<'_, 'static>, fields: &[String]) -> Result<Value> {
        if let [field] = fields {
            return Self::select_field(value, field);
        }
        fields
            .iter()
            .map(|field| Self::select_field(value, field).map(|value| (field.as_str(), value)))
            .collect::<Result<VObject>>()
            .map(Value::from)
    }

    fn select_field(value: Peek<'_, 'static>, key: &str) -> Result<Value> {
        let field = Self::field(value, key)?;
        if let Ok(value) = field.get::<Value>() {
            return Ok(value.clone());
        }
        peek_to_value(field).wrap_err("projecting the selected field")
    }

    pub(crate) fn field<'a>(value: Peek<'a, 'static>, selector: &str) -> Result<Peek<'a, 'static>> {
        // A literal key wins over traversal for records such as work item fields.
        if selector.contains('.') {
            if let Some(child) = Self::named_field(value, selector) {
                return Ok(child);
            }
            let mut current = value;
            for part in selector.split('.') {
                current = Self::select_member(current.innermost_peek(), part)?;
            }
            return Ok(current);
        }
        Self::select_member(value, selector)
    }

    fn select_member<'a>(
        mut value: Peek<'a, 'static>,
        selector: &str,
    ) -> Result<Peek<'a, 'static>> {
        // A variable chain lowers to separate select commands. It must follow
        // the same optional records as a single dotted selection.
        while let Ok(option) = value.into_option() {
            value = option
                .value()
                .ok_or_else(|| eyre::eyre!("cannot select {selector:?} through None"))?
                .innermost_peek();
        }
        if let Some(child) = Self::named_field(value, selector) {
            return Ok(child);
        }
        if let Some((key, indices)) = Self::indexed_field(selector)
            && let Some(mut child) = Self::named_field(value, key)
        {
            for index in indices {
                let Some(rows) = ShellListView::new(child) else {
                    bail!("cannot select {selector:?}: expected a list before index {index}");
                };
                let Some(item) = rows.get(index) else {
                    bail!(
                        "cannot select {selector:?}: list index {index} is out of range for {} items",
                        rows.len()
                    );
                };
                child = item;
            }
            return Ok(child);
        }
        bail!(
            "no selectable field {selector:?} on {}",
            value.shape().type_name()
        );
    }

    pub(crate) fn indexed_field(selector: &str) -> Option<(&str, Vec<usize>)> {
        let (field, suffix) = selector.split_once('[')?;
        let indices = suffix
            .strip_suffix(']')?
            .split("][")
            .map(|index| {
                index
                    .parse::<usize>()
                    .ok()
                    .filter(|_| index.bytes().all(|byte| byte.is_ascii_digit()))
            })
            .collect::<Option<_>>()?;
        Some((field, indices))
    }

    pub(crate) fn named_field<'a>(
        value: Peek<'a, 'static>,
        key: &str,
    ) -> Option<Peek<'a, 'static>> {
        if let Ok(dynamic) = value.get::<Value>() {
            return dynamic.as_object()?.get(key).map(Peek::new);
        }
        if let Ok(record) = value.into_struct() {
            return record
                .fields()
                .find(|(field, _)| Self::is_selectable(field) && field.effective_name() == key)
                .map(|(_, child)| child);
        }
        let enumeration = value.into_enum().ok()?;
        // Common-field enum dot-access is only permitted for fields present
        // with matching shapes across every variant of the enum.
        if !Self::selectable_fields(value.shape()).any(|field| field.effective_name() == key) {
            return None;
        }
        let variant = enumeration.active_variant().ok()?;
        match variant.data.kind {
            StructKind::Struct => enumeration
                .fields()
                .find(|(field, _)| Self::is_selectable(field) && field.effective_name() == key)
                .map(|(_, child)| child),
            StructKind::TupleStruct | StructKind::Tuple if variant.data.fields.len() == 1 => {
                let payload = enumeration.field(0).ok()??.innermost_peek();
                Self::named_field(payload, key)
            }
            _ => None,
        }
    }

    /// Return selectable fields of a struct, or fields common to every variant
    /// of an enum (including through single-field newtype variant payloads).
    pub(crate) fn selectable_fields(shape: &'static Shape) -> impl Iterator<Item = &'static Field> {
        let mut visited = HashSet::new();
        Self::collect_selectable_fields(shape, &mut visited).into_iter()
    }

    fn collect_selectable_fields(
        shape: &'static Shape,
        visited: &mut HashSet<&'static Shape>,
    ) -> Vec<&'static Field> {
        let Some(shape) = crate::shell_pipeline_shape::ShellPipelineShape::innermost(shape) else {
            return Vec::new();
        };
        if !visited.insert(shape) {
            return Vec::new();
        }
        let fields = match shape.ty {
            Type::User(UserType::Struct(record)) => record
                .fields
                .iter()
                .filter(|field| Self::is_selectable(field))
                .collect(),
            Type::User(UserType::Enum(enumeration))
                if !shape.has_any_proxy() && !enumeration.variants.is_empty() =>
            {
                let mut variant_sets =
                    enumeration
                        .variants
                        .iter()
                        .map(|variant| match variant.data.kind {
                            StructKind::Struct => variant
                                .data
                                .fields
                                .iter()
                                .filter(|field| Self::is_selectable(field))
                                .collect::<Vec<_>>(),
                            StructKind::TupleStruct | StructKind::Tuple
                                if variant.data.fields.len() == 1
                                    && Self::is_selectable(&variant.data.fields[0]) =>
                            {
                                let mut branch_visited = visited.clone();
                                Self::collect_selectable_fields(
                                    variant.data.fields[0].shape(),
                                    &mut branch_visited,
                                )
                            }
                            _ => Vec::new(),
                        });
                let Some(first) = variant_sets.next() else {
                    return Vec::new();
                };
                let rest: Vec<Vec<&'static Field>> = variant_sets.collect();
                first
                    .into_iter()
                    .filter(|candidate| {
                        let candidate_shape =
                            crate::shell_pipeline_shape::ShellPipelineShape::innermost(
                                candidate.shape(),
                            );
                        rest.iter().all(|fields| {
                            fields.iter().any(|other| {
                                other.effective_name() == candidate.effective_name()
                                    && crate::shell_pipeline_shape::ShellPipelineShape::innermost(
                                        other.shape(),
                                    ) == candidate_shape
                            })
                        })
                    })
                    .collect()
            }
            _ => Vec::new(),
        };
        visited.remove(shape);
        fields
    }

    fn is_selectable(field: &Field) -> bool {
        !field.is_sensitive() && !field.should_skip_serializing_unconditional()
    }
}

cloud_terrastodon_registry::register_agent_command!(SelectCommand, effects = []);

#[cfg(test)]
mod tests {
    use super::*;
    use crate::LimitCommand;
    use crate::shell_pipeline_shape::ShellPipelineShape;
    use cloud_terrastodon_app::OutputFormat;
    use cloud_terrastodon_azure_devops_types::AzureDevOpsOrganizationUrl;
    use cloud_terrastodon_azure_devops_types::AzureDevOpsWorkItemUrl;
    use teamy_cancellation::CancellationToken;

    #[test]
    fn dotted_select_checks_nested_fields_and_prefers_literal_keys() -> Result<()> {
        #[derive(Facet)]
        struct Source {
            auth_source: String,
        }
        #[derive(Facet)]
        struct Row {
            values: Vec<Source>,
        }
        let select = |field: &str| SelectCommand {
            each: None,
            fields: vec![field.to_owned()],
            parallel: true,
            throttle_limit: None,
        };
        let field = select("values[0].auth_source");
        assert!(
            ShellPipelineShape::reflected(Row::SHAPE)
                .selected(&field)?
                .is_some()
        );
        assert!(
            ShellPipelineShape::reflected(Row::SHAPE)
                .selected(&select("values[0].missing"))
                .is_err()
        );
        CancellationToken::new().with_scope(|scope| {
            let row = Row { values: vec![Source { auth_source: "pat".to_owned() }] };
            let result = field.invoke(Some(CliOutput::facet(row)), &scope)?;
            assert_eq!(result.peek_facet().unwrap().get::<String>()?, "pat");
            let dynamic = facet_value::value!({ "value.auth_source": "flat", "value": { "auth_source": "nested" } });
            let result = select("value.auth_source").invoke(Some(CliOutput::facet(dynamic)), &scope)?;
            assert_eq!(result.peek_facet().unwrap().get::<Value>()?, &Value::from("flat"));
            Ok(())
        })
    }

    #[test]
    fn indexes_a_typed_collection_without_materializing_its_rows() -> Result<()> {
        #[derive(Facet)]
        struct Row {
            name: &'static str,
        }

        CancellationToken::new().with_scope(|scope| {
            let rows = CliOutput::facet(vec![Row { name: "first" }, Row { name: "second" }]);
            let select = |index: usize| {
                SelectCommand {
                    each: None,
                    fields: vec![index.to_string()],
                    parallel: true,
                    throttle_limit: None,
                }
                .invoke(Some(rows.clone_value()), &scope)
            };
            let second = select(1)?;
            assert_eq!(second.peek_facet().unwrap().get::<Row>()?.name, "second");
            assert!(select(2).is_err());
            Ok(())
        })
    }

    #[test]
    fn filters_text_literally_and_preserves_matching_line_endings() -> Result<()> {
        CancellationToken::new().with_scope(|scope| {
            let text =
                "role,, internal\r\nROLE,, internal\nrole, internal\r\nrole,, internal final";
            let select = |arguments: &[&str], input| {
                SelectCommand {
                    each: None,
                    fields: arguments
                        .iter()
                        .map(|argument| (*argument).to_owned())
                        .collect(),
                    parallel: true,
                    throttle_limit: None,
                }
                .invoke(Some(input), &scope)
            };
            let output = select(&["role,,", "internal"], CliOutput::facet(Value::from(text)))?;
            assert_eq!(
                output.render(Some(OutputFormat::Text), false, &scope)?,
                Some("role,, internal\r\nrole,, internal final".to_owned()),
            );
            let output = select(&["final"], output)?;
            assert_eq!(
                output.peek_facet().unwrap().get::<String>()?,
                "role,, internal final",
            );
            let output = select(&["absent"], output)?;
            assert_eq!(output.peek_facet().unwrap().get::<String>()?, "");
            let output = select(
                &["groups[0]"],
                CliOutput::facet("groups[0]\ngroups0\ngroups[1]\n"),
            )?;
            assert_eq!(output.peek_facet().unwrap().get::<String>()?, "groups[0]\n");
            Ok(())
        })
    }

    #[test]
    fn projects_work_item_url_fields_before_searching_its_text_proxy() -> Result<()> {
        let url: AzureDevOpsWorkItemUrl<'static> =
            "https://dev.azure.com/example/_apis/wit/workitems/42".parse()?;
        let input = CliOutput::facet(url.clone());
        CancellationToken::new().with_scope(|scope| {
            let select = |selector: &str| {
                SelectCommand {
                    each: None,
                    fields: vec![selector.to_owned()],
                    parallel: true,
                    throttle_limit: None,
                }
                .invoke(Some(input.clone_value()), &scope)
            };
            let organization = select("org_id")?;
            assert_eq!(
                organization
                    .peek_facet()
                    .unwrap()
                    .innermost_peek()
                    .get::<AzureDevOpsOrganizationUrl>()?,
                url.org_id.as_ref(),
            );
            let fields = select("org_id, work_item_id")?;
            let fields = fields.peek_facet().unwrap().get::<Value>()?;
            assert_eq!(
                fields.as_object().unwrap()["work_item_id"],
                Value::from(42_i32)
            );

            let matches = select("/workitems/42")?;
            assert_eq!(
                matches.peek_facet().unwrap().get::<String>()?,
                &url.to_string()
            );
            Ok(())
        })
    }

    #[test]
    fn preserves_selected_keys_on_records_and_each_row() -> Result<()> {
        #[derive(Facet)]
        struct Row {
            #[facet(rename = "displayName")]
            name: &'static str,
            count: u64,
            ignored: bool,
        }

        CancellationToken::new().with_scope(|scope| {
            let row = || Row {
                name: "First",
                count: 9,
                ignored: true,
            };
            let select = |fields: &[&str], input| {
                SelectCommand {
                    each: None,
                    fields: fields.iter().copied().map(str::to_owned).collect(),
                    parallel: true,
                    throttle_limit: None,
                }
                .invoke(Some(input), &scope)
            };
            let fields = ["count,", "displayName"];
            let output = select(&fields, CliOutput::facet(row()))?;
            let record = output.peek_facet().unwrap().get::<Value>()?;
            let record = record.as_object().unwrap();
            assert_eq!(
                record.keys().map(|key| key.as_str()).collect::<Vec<_>>(),
                ["count", "displayName"]
            );
            assert_eq!(record.get("count"), Some(&Value::from(9_u64)));
            let typed_count = select(&["count"], output.clone_value())?;
            assert_eq!(*typed_count.peek_facet().unwrap().get::<u64>()?, 9);
            assert!(select(&["ignored"], output).is_err());

            let rows = select(&fields, CliOutput::facet([row(), row()]))?;
            let output = select(&["displayName"], rows)?;
            let names = output.peek_facet().unwrap().get::<Value>()?;
            assert_eq!(
                names.as_array().unwrap().as_slice(),
                &[Value::from("First"), Value::from("First")]
            );
            assert!(select(&["count,,displayName"], CliOutput::facet(row())).is_err());
            assert!(select(&["count,count"], CliOutput::facet(row())).is_err());
            Ok(())
        })
    }

    #[test]
    fn projects_nested_lists_and_can_limit_before_or_after_selection() -> Result<()> {
        #[derive(Facet)]
        struct Row {
            #[facet(rename = "displayName")]
            name: &'static str,
        }

        #[derive(Facet)]
        struct Record {
            records: Vec<Row>,
            #[facet(sensitive)]
            secret: &'static str,
        }

        CancellationToken::new().with_scope(|scope| {
            let fixture = || {
                CliOutput::facet(Record {
                    records: vec![Row { name: "First" }, Row { name: "Second" }],
                    secret: "never selected",
                })
            };
            let select = |name: &str, input| {
                SelectCommand {
                    each: None,
                    fields: vec![name.to_owned()],
                    parallel: true,
                    throttle_limit: None,
                }
                .invoke(Some(input), &scope)
            };
            let limit = |input| -> Result<CliOutput> {
                LimitCommand {
                    count: "1".parse()?,
                }
                .invoke(Some(input), &scope)
            };

            let output = limit(select("displayName", select("records", fixture())?)?)?;
            assert_eq!(
                output.peek_facet().unwrap().get::<Vec<Value>>()?,
                &[Value::from("First")]
            );

            let output = select("displayName", limit(select("records", fixture())?)?)?;
            let value = output.peek_facet().unwrap().get::<Value>()?;
            assert_eq!(
                value.as_array().unwrap().as_slice(),
                &[Value::from("First")]
            );
            let output = select("records[1]", fixture())?;
            assert_eq!(output.peek_facet().unwrap().get::<Row>()?.name, "Second");
            let args = SelectCommand {
                each: None,
                fields: vec!["records[1]".to_owned()],
                parallel: true,
                throttle_limit: None,
            };
            assert!(matches!(
                ShellPipelineShape::reflected(Record::SHAPE).selected(&args)?,
                Some(ShellPipelineShape::Serialized(shape)) if shape == Row::SHAPE
            ));
            let Err(error) = select("records[2]", fixture()) else {
                panic!("the index should be out of range");
            };
            assert!(error.to_string().contains("list index 2 is out of range"));
            assert!(select("secret", fixture()).is_err());
            Ok(())
        })
    }

    #[test]
    fn common_enum_fields_support_direct_selection_and_reject_variant_only_fields() -> Result<()> {
        #[derive(Facet)]
        struct Alpha {
            operation: String,
            only_alpha: u32,
        }
        #[derive(Facet)]
        struct Beta {
            operation: String,
            only_beta: bool,
        }
        #[derive(Facet)]
        #[repr(u8)]
        #[allow(dead_code)]
        enum Envelope {
            First(Box<Alpha>),
            Second(Box<Beta>),
        }
        #[derive(Facet)]
        #[repr(u8)]
        #[allow(dead_code)]
        enum InlineVariants {
            One { id: u32, a: String },
            Two { id: u32, b: bool },
        }
        let select = |field: &str| SelectCommand {
            each: None,
            fields: vec![field.to_owned()],
            parallel: true,
            throttle_limit: None,
        };
        assert!(
            ShellPipelineShape::reflected(Envelope::SHAPE)
                .selected(&select("operation"))?
                .is_some()
        );
        assert!(
            ShellPipelineShape::reflected(Envelope::SHAPE)
                .selected(&select("only_alpha"))
                .is_err()
        );
        assert!(
            ShellPipelineShape::reflected(InlineVariants::SHAPE)
                .selected(&select("id"))?
                .is_some()
        );
        assert!(
            ShellPipelineShape::reflected(InlineVariants::SHAPE)
                .selected(&select("a"))
                .is_err()
        );
        CancellationToken::new().with_scope(|scope| {
            let first = Envelope::First(Box::new(Alpha {
                operation: "op::alpha".to_owned(),
                only_alpha: 7,
            }));
            let second = Envelope::Second(Box::new(Beta {
                operation: "op::beta".to_owned(),
                only_beta: true,
            }));
            let out_a = select("operation").invoke(Some(CliOutput::facet(first)), &scope)?;
            assert_eq!(out_a.peek_facet().unwrap().get::<String>()?, "op::alpha");
            let out_b = select("operation").invoke(Some(CliOutput::facet(second)), &scope)?;
            assert_eq!(out_b.peek_facet().unwrap().get::<String>()?, "op::beta");
            let inline = InlineVariants::Two { id: 42, b: false };
            let out_id = select("id").invoke(Some(CliOutput::facet(inline)), &scope)?;
            assert_eq!(*out_id.peek_facet().unwrap().get::<u32>()?, 42);
            assert!(
                select("only_alpha")
                    .invoke(
                        Some(CliOutput::facet(Envelope::First(Box::new(Alpha {
                            operation: "op::alpha".to_owned(),
                            only_alpha: 7,
                        })))),
                        &scope,
                    )
                    .is_err()
            );
            Ok(())
        })
    }
}
