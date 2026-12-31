use crate::ShellPipelineShape;
use cloud_terrastodon_registry::RegisteredShape;
use eyre::Result;
use facet::Facet;

#[derive(Debug, Clone, Facet)]
#[repr(u8)]
pub enum SavedPipelineShape {
    Reflected {
        value: RegisteredShape,
        pipeline_rows: Option<RegisteredShape>,
    },
    Serialized(RegisteredShape),
    List(RegisteredShape),
    Projection {
        fields: Vec<(String, RegisteredShape)>,
        list: bool,
    },
}

impl SavedPipelineShape {
    pub fn capture(shape: &ShellPipelineShape) -> Result<Self> {
        let id = RegisteredShape::from_shape;
        Ok(match shape {
            ShellPipelineShape::Foreign(_) => {
                eyre::bail!("Foreign pipeline types cannot be saved");
            }
            ShellPipelineShape::Reflected {
                value,
                pipeline_rows,
            } => Self::Reflected {
                value: id(value),
                pipeline_rows: pipeline_rows.map(id),
            },
            ShellPipelineShape::Serialized(value) => Self::Serialized(id(value)),
            ShellPipelineShape::List(item) => Self::List(id(item)),
            ShellPipelineShape::Projection { fields, list } => Self::Projection {
                fields: fields
                    .iter()
                    .map(|(name, ty)| (name.clone(), id(ty)))
                    .collect(),
                list: *list,
            },
        })
    }
    pub fn restore(self) -> ShellPipelineShape {
        match self {
            Self::Reflected {
                value,
                pipeline_rows,
            } => ShellPipelineShape::Reflected {
                value: value.shape(),
                pipeline_rows: pipeline_rows.map(RegisteredShape::shape),
            },
            Self::List(item) => ShellPipelineShape::List(item.shape()),
            Self::Serialized(value) => ShellPipelineShape::Serialized(value.shape()),
            Self::Projection { fields, list } => ShellPipelineShape::Projection {
                fields: fields
                    .into_iter()
                    .map(|(name, ty)| (name, ty.shape()))
                    .collect(),
                list,
            },
        }
    }
}
