use crate::reflected_field_shape::ReflectedFieldShape;
use crate::reflected_object_inspector_column::ReflectedObjectInspectorColumn;
use crate::reflected_object_inspector_row::ReflectedObjectInspectorRow;
use crate::reflected_object_inspector_sort::ReflectedObjectInspectorSort;
use crate::reflected_value::ReflectedValue;
use facet::Def;
use facet_reflect::Peek;
use std::collections::HashSet;

const MAX_DEPTH: usize = 8;
const LIST_PAGE_SIZE: usize = 50;
const VALUE_PREVIEW_LIMIT: usize = 256;

/// Hierarchical node built from a Facet value so sibling sorting and ancestor-preserving
/// filtering keep every expanded field's children directly beneath their parent.
pub(crate) struct ReflectedObjectInspectorNode<'a> {
    pub path: String,
    pub depth: usize,
    pub name: String,
    pub type_name: String,
    pub value: Option<ReflectedValue<'a>>,
    pub value_preview: String,
    pub numeric_sort_key: Option<i128>,
    pub redacted: bool,
    pub expandable: bool,
    pub matched: bool,
    pub children: Vec<Self>,
}

impl<'a> ReflectedObjectInspectorNode<'a> {
    /// Collect, filter, sort, and flatten visible rows for `value`.
    pub(crate) fn collect_visible_rows(
        value: ReflectedValue<'a>,
        expanded: &HashSet<String>,
        filter: &str,
        sort: ReflectedObjectInspectorSort,
    ) -> Vec<ReflectedObjectInspectorRow<'a>> {
        let needle = filter.trim().to_lowercase();
        let filtering = !needle.is_empty();
        let mut roots = Self::collect_root_nodes(value, expanded, filtering);
        for node in &mut roots {
            if let Some(shape) = value.field_shape(&node.name) {
                node.apply_shape(shape);
            }
        }
        if filtering {
            roots = Self::filter_nodes(roots, &needle);
        }
        Self::sort_nodes(&mut roots, sort);
        let mut out = Vec::new();
        Self::flatten_nodes(roots, expanded, filtering, &mut out);
        out
    }

    fn apply_shape(&mut self, shape: ReflectedFieldShape) {
        if let Some(name) = shape.display() {
            self.type_name = name;
        }
        for child in &mut self.children {
            if let Some(child_shape) = shape.child(&child.name) {
                child.apply_shape(child_shape);
            }
        }
    }

    fn collect_root_nodes(
        value: ReflectedValue<'a>,
        expanded: &HashSet<String>,
        expand_all_for_filter: bool,
    ) -> Vec<Self> {
        let Some(unwrapped) = value.table_value() else {
            return vec![Self::leaf_node(
                "value".to_owned(),
                0,
                "value".to_owned(),
                value.type_name_display(),
                None,
                false,
            )];
        };
        let mut nodes = Vec::new();
        if !Self::collect_children(
            unwrapped.peek(),
            "",
            0,
            expanded,
            expand_all_for_filter,
            &mut nodes,
        ) {
            nodes.push(Self::leaf_node(
                "value".to_owned(),
                0,
                "value".to_owned(),
                unwrapped.type_name_display(),
                Some(unwrapped),
                false,
            ));
        }
        nodes
    }

    fn leaf_node(
        path: String,
        depth: usize,
        name: String,
        type_name: String,
        value: Option<ReflectedValue<'a>>,
        redacted: bool,
    ) -> Self {
        let (value_preview, numeric_sort_key) = if redacted {
            ("Redacted".to_owned(), None)
        } else if let Some(val) = value {
            let text = val.table_text().unwrap_or_else(|| "—".to_owned());
            let (number, _) = val.table_sort_key();
            (text, number)
        } else {
            ("—".to_owned(), None)
        };
        Self {
            path,
            depth,
            name,
            type_name,
            value,
            value_preview,
            numeric_sort_key,
            redacted,
            expandable: false,
            matched: true,
            children: Vec::new(),
        }
    }

    fn collect_children(
        peek: Peek<'a, 'static>,
        prefix: &str,
        depth: usize,
        expanded: &HashSet<String>,
        expand_all_for_filter: bool,
        out: &mut Vec<Self>,
    ) -> bool {
        if depth >= MAX_DEPTH {
            return false;
        }
        if let Ok(option) = peek.into_option() {
            return option.value().is_some_and(|inner| {
                Self::collect_children(inner, prefix, depth, expanded, expand_all_for_filter, out)
            });
        }
        if let Ok(pointer) = peek.into_pointer() {
            return pointer.borrow_inner().is_some_and(|inner| {
                Self::collect_children(inner, prefix, depth, expanded, expand_all_for_filter, out)
            });
        }
        if let Ok(result) = peek.into_result() {
            if let Some(ok) = result.ok() {
                out.push(Self::child_node(
                    prefix,
                    "Ok",
                    ok,
                    depth,
                    false,
                    expanded,
                    expand_all_for_filter,
                ));
            } else if let Some(err) = result.err() {
                out.push(Self::child_node(
                    prefix,
                    "Err",
                    err,
                    depth,
                    false,
                    expanded,
                    expand_all_for_filter,
                ));
            }
            return true;
        }
        if let Ok(dynamic) = peek.into_dynamic_value() {
            if let Some(entries) = dynamic.object_iter() {
                for (key, child) in entries {
                    out.push(Self::child_node(
                        prefix,
                        key,
                        child,
                        depth,
                        false,
                        expanded,
                        expand_all_for_filter,
                    ));
                }
                return true;
            }
            if let Some(items) = dynamic.array_iter() {
                for (index, child) in items.take(LIST_PAGE_SIZE).enumerate() {
                    let name = format!("[{index}]");
                    out.push(Self::child_node(
                        prefix,
                        &name,
                        child,
                        depth,
                        false,
                        expanded,
                        expand_all_for_filter,
                    ));
                }
                return true;
            }
            return false;
        }
        if let Ok(map) = peek.into_map() {
            let mut entries: Vec<_> = map
                .iter()
                .enumerate()
                .map(|(index, (key, val))| {
                    let key_name = if matches!(key.shape().def, Def::Scalar) {
                        key.to_string()
                    } else {
                        format!("[{index}]")
                    };
                    (key_name, val)
                })
                .collect();
            entries.sort_unstable_by(|(left, _), (right, _)| left.cmp(right));
            for (key_name, val) in entries.into_iter().take(LIST_PAGE_SIZE) {
                out.push(Self::child_node(
                    prefix,
                    &key_name,
                    val,
                    depth,
                    false,
                    expanded,
                    expand_all_for_filter,
                ));
            }
            return true;
        }
        if let Ok(list) = peek.into_list_like() {
            for (index, child) in list.iter().take(LIST_PAGE_SIZE).enumerate() {
                let name = format!("[{index}]");
                out.push(Self::child_node(
                    prefix,
                    &name,
                    child,
                    depth,
                    false,
                    expanded,
                    expand_all_for_filter,
                ));
            }
            return true;
        }
        if ReflectedValue::scalar_proxy_text(peek).is_some() {
            return false;
        }
        if let Ok(record) = peek.into_struct() {
            for (index, field) in record.ty().fields.iter().enumerate() {
                if field.should_skip_serializing_unconditional() {
                    continue;
                }
                let name = field.effective_name();
                if field.is_sensitive() {
                    let path = join_path(prefix, name);
                    out.push(Self::leaf_node(
                        path,
                        depth,
                        name.to_owned(),
                        ReflectedValue::shape_type_name(field.shape()),
                        None,
                        true,
                    ));
                } else if let Ok(child) = record.field(index) {
                    out.push(Self::child_node(
                        prefix,
                        name,
                        child,
                        depth,
                        false,
                        expanded,
                        expand_all_for_filter,
                    ));
                }
            }
            return true;
        }
        if let Ok(enumeration) = peek.into_enum()
            && let Ok(variant) = enumeration.active_variant()
            && !variant.data.fields.is_empty()
        {
            for (index, field) in variant.data.fields.iter().enumerate() {
                if field.should_skip_serializing_unconditional() {
                    continue;
                }
                let name = field.effective_name();
                if field.is_sensitive() {
                    let path = join_path(prefix, name);
                    out.push(Self::leaf_node(
                        path,
                        depth,
                        name.to_owned(),
                        ReflectedValue::shape_type_name(field.shape()),
                        None,
                        true,
                    ));
                } else if let Ok(Some(child)) = enumeration.field(index) {
                    out.push(Self::child_node(
                        prefix,
                        name,
                        child,
                        depth,
                        false,
                        expanded,
                        expand_all_for_filter,
                    ));
                }
            }
            return true;
        }
        false
    }

    fn child_node(
        prefix: &str,
        name: &str,
        child: Peek<'a, 'static>,
        depth: usize,
        redacted: bool,
        expanded: &HashSet<String>,
        expand_all_for_filter: bool,
    ) -> Self {
        let path = join_path(prefix, name);
        let reflected = ReflectedValue::from_peek(child);
        let type_name = reflected.type_name_display();
        let expandable = !redacted && depth + 1 < MAX_DEPTH && reflected.is_complex();
        let (value_preview, numeric_sort_key) = if redacted {
            ("Redacted".to_owned(), None)
        } else if expandable {
            (reflected.redacted_json_preview(VALUE_PREVIEW_LIMIT), None)
        } else {
            let text = reflected.table_text().unwrap_or_else(|| "—".to_owned());
            let (number, _) = reflected.table_sort_key();
            (text, number)
        };
        let mut children = Vec::new();
        if expandable && (expand_all_for_filter || expanded.contains(&path)) {
            let _ = Self::collect_children(
                child,
                &path,
                depth + 1,
                expanded,
                expand_all_for_filter,
                &mut children,
            );
        }
        Self {
            path,
            depth,
            name: name.to_owned(),
            type_name,
            value: (!redacted).then_some(reflected),
            value_preview,
            numeric_sort_key,
            redacted,
            expandable,
            matched: true,
            children,
        }
    }

    fn self_matches(&self, needle: &str) -> bool {
        if self.name.to_lowercase().contains(needle)
            || self.path.to_lowercase().contains(needle)
            || self.type_name.to_lowercase().contains(needle)
        {
            return true;
        }
        if self.redacted {
            return "redacted".contains(needle);
        }
        self.value_preview.to_lowercase().contains(needle)
    }

    fn filter_nodes(nodes: Vec<Self>, needle: &str) -> Vec<Self> {
        let mut kept = Vec::new();
        for mut node in nodes {
            let direct_match = node.self_matches(needle);
            let matching_children = Self::filter_nodes(node.children, needle);
            if direct_match || !matching_children.is_empty() {
                node.matched = direct_match;
                node.children = matching_children;
                kept.push(node);
            }
        }
        kept
    }

    fn sort_nodes(nodes: &mut [Self], sort: ReflectedObjectInspectorSort) {
        if let Some(column) = sort.column {
            nodes.sort_by(|left, right| {
                let ordering = match column {
                    ReflectedObjectInspectorColumn::Column => left
                        .name
                        .to_lowercase()
                        .cmp(&right.name.to_lowercase())
                        .then_with(|| left.path.cmp(&right.path)),
                    ReflectedObjectInspectorColumn::DataType => left
                        .type_name
                        .to_lowercase()
                        .cmp(&right.type_name.to_lowercase())
                        .then_with(|| left.name.to_lowercase().cmp(&right.name.to_lowercase())),
                    ReflectedObjectInspectorColumn::Value => left
                        .numeric_sort_key
                        .cmp(&right.numeric_sort_key)
                        .then_with(|| {
                            left.value_preview
                                .to_lowercase()
                                .cmp(&right.value_preview.to_lowercase())
                        })
                        .then_with(|| left.name.to_lowercase().cmp(&right.name.to_lowercase())),
                };
                if sort.descending {
                    ordering.reverse()
                } else {
                    ordering
                }
            });
        }
        for node in nodes {
            Self::sort_nodes(&mut node.children, sort);
        }
    }

    fn flatten_nodes(
        nodes: Vec<Self>,
        expanded: &HashSet<String>,
        filtering: bool,
        out: &mut Vec<ReflectedObjectInspectorRow<'a>>,
    ) {
        for node in nodes {
            let has_visible_children = !node.children.is_empty();
            let is_open =
                node.expandable && (has_visible_children || expanded.contains(&node.path));
            let is_context = filtering && !node.matched;
            let children = node.children;
            out.push(ReflectedObjectInspectorRow {
                path: node.path,
                depth: node.depth,
                name: node.name,
                type_name: node.type_name,
                value: node.value,
                value_preview: node.value_preview,
                redacted: node.redacted,
                expandable: node.expandable,
                is_open,
                is_context,
            });
            Self::flatten_nodes(children, expanded, filtering, out);
        }
    }
}

fn join_path(prefix: &str, name: &str) -> String {
    if prefix.is_empty() {
        name.to_owned()
    } else if name.starts_with('[') {
        format!("{prefix}{name}")
    } else {
        format!("{prefix}.{name}")
    }
}
