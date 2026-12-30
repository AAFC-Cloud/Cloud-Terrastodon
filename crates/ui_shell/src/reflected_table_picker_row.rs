use crate::reflected_value::ReflectedValue;

/// Associates a reflected inline table row with its source index for picker activation.
#[derive(Clone, Copy)]
pub(crate) struct ReflectedTablePickerRow<'row> {
    pub original: usize,
    pub value: ReflectedValue<'row>,
}

impl<'row> From<ReflectedTablePickerRow<'row>> for ReflectedValue<'row> {
    fn from(row: ReflectedTablePickerRow<'row>) -> Self {
        row.value
    }
}
