use crate::reflected_value::ReflectedValue;

/// One flattened visible row rendered by
/// [`crate::reflected_object_inspector::ReflectedObjectInspector`].
pub(crate) struct ReflectedObjectInspectorRow<'a> {
    pub path: String,
    pub depth: usize,
    pub name: String,
    pub type_name: String,
    pub value: Option<ReflectedValue<'a>>,
    pub value_preview: String,
    pub redacted: bool,
    pub expandable: bool,
    pub is_open: bool,
    pub is_context: bool,
}
