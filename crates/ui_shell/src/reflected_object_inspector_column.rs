/// Sortable column in a [`crate::reflected_object_inspector::ReflectedObjectInspector`] Rich table.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ReflectedObjectInspectorColumn {
    Column,
    DataType,
    Value,
}

impl ReflectedObjectInspectorColumn {
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Column => "Column",
            Self::DataType => "Data type",
            Self::Value => "Value",
        }
    }
}
