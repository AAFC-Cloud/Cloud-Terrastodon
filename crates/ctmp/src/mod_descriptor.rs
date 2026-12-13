use crate::Command;
use crate::Thing;
use crate::TypeGraph;
use eyre::Result;
use facet::Facet;
use std::collections::BTreeMap;

#[derive(Debug, Clone, PartialEq, Eq, Facet)]
pub struct ModDescriptor {
    pub id: String,
    pub commands: Vec<Command>,
    pub things: BTreeMap<String, Thing>,
}

impl ModDescriptor {
    pub fn from_cli<T: Facet<'static>>(id: &str, aliases: &[&str]) -> Result<Self> {
        let config = figue::builder::<T>()?.build();
        let mut types = TypeGraph::new(id);
        let mut command = Command::new(id, aliases);
        command.reflect::<T>(&config.schema, &mut types)?;
        Ok(Self {
            id: id.to_owned(),
            commands: vec![command],
            things: types.finish(),
        })
    }
}
