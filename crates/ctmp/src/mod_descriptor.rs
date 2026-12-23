use crate::Command;
use crate::MODEL_BACKEND_CHAT_FRAME_TYPE_ID;
use crate::MODEL_BACKEND_CHAT_REQUEST_TYPE_ID;
use crate::MODEL_BACKEND_LIST_TYPE_ID;
use crate::ModelBackendRoutes;
use crate::Output;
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

    /// Return the command paths implementing the shared CTMP model-backend
    /// contract when this mod advertises both model listing and chat streaming.
    pub fn model_backend_routes(&self) -> Option<ModelBackendRoutes> {
        let mut list_command_path = None;
        let mut chat_command_path = None;
        let mut stack: Vec<(Vec<String>, &Command)> = self
            .commands
            .iter()
            .map(|command| (vec![command.name.clone()], command))
            .collect();
        while let Some((path, command)) = stack.pop() {
            if let Some(contract) = &command.contract {
                if list_command_path.is_none()
                    && matches!(&contract.output, Output::Value(id) if id == MODEL_BACKEND_LIST_TYPE_ID)
                {
                    list_command_path = Some(path.clone());
                }
                if chat_command_path.is_none()
                    && contract.input == MODEL_BACKEND_CHAT_REQUEST_TYPE_ID
                    && matches!(&contract.output, Output::Stream(id) if id == MODEL_BACKEND_CHAT_FRAME_TYPE_ID)
                {
                    chat_command_path = Some(path.clone());
                }
            }
            for child in command.children.iter().rev() {
                let mut child_path = path.clone();
                child_path.push(child.name.clone());
                stack.push((child_path, child));
            }
        }
        Some(ModelBackendRoutes {
            list_command_path: list_command_path?,
            chat_command_path: chat_command_path?,
        })
    }
}
