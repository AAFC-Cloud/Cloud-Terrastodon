use crate::reflected_table_link::ReflectedTableLink;
use crate::reflected_table_semantics::ReflectedTableSemantics;

/// Generic Facet-backed semantics for tables with no host-specific value renderers.
#[derive(Clone, Copy, Debug, Default)]
pub struct DefaultReflectedTableSemantics;

impl<O: ReflectedTableLink> ReflectedTableSemantics<O> for DefaultReflectedTableSemantics {}
