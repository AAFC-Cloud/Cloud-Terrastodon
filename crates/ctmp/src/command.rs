use crate::Argument;
use crate::Contract;
use crate::Output;
use crate::TypeGraph;
use cloud_terrastodon_registry::RegisteredOperation;
use eyre::Result;
use facet::Def;
use facet::Facet;
use facet::Shape;
use facet::Type;
use facet::UserType;
use figue::Schema;

/// A spelling tree. The host only resolves a route within an active mod.
#[derive(Debug, Clone, PartialEq, Eq, Facet)]
pub struct Command {
    #[facet(default)]
    pub supports_pause: bool,
    #[facet(default)]
    /// Qualified Thing for optional terminal summaries.
    pub summary_type: Option<String>,
    #[facet(default)]
    /// Custom control name to argument Thing.
    pub controls: std::collections::BTreeMap<String, String>,
    pub name: String,
    pub aliases: Vec<String>,
    pub description: Option<String>,
    pub details: Option<String>,
    pub arguments: Vec<Argument>,
    #[facet(recursive_type)]
    pub children: Vec<Command>,
    pub contract: Option<Contract>,
    /// All capabilities must be present, including any required by ancestors.
    #[facet(default, skip_serializing_if = Vec::is_empty)]
    pub required_contexts: Vec<crate::ShellContextKind>,
    #[facet(default, skip_serializing_if = Option::is_none)]
    pub navigation: Option<crate::Navigation>,
    /// Opt in to a specific operation transport.
    #[facet(default, skip_serializing_if = Option::is_none)]
    pub transport: Option<String>,
    /// A required text argument that may instead come from a pipeline.
    #[facet(default, skip_serializing_if = Option::is_none)]
    pub pipeline_text: Option<String>,
    /// Optional boolean argument name that switches this command into streaming output mode.
    #[facet(default, skip_serializing_if = Option::is_none)]
    pub stream_flag: Option<String>,
    /// Qualified Thing emitted per item when `stream_flag` activates streaming output.
    #[facet(default, skip_serializing_if = Option::is_none)]
    pub stream_output: Option<String>,
    /// Optional control command name for pushing incremental text chunks into a running call.
    #[facet(default, skip_serializing_if = Option::is_none)]
    pub stream_input_control: Option<String>,
    /// Optional control command name signalling end-of-input for a streaming call.
    #[facet(default, skip_serializing_if = Option::is_none)]
    pub stream_end_control: Option<String>,
}

impl Command {
    pub fn new(name: &str, aliases: &[&str]) -> Self {
        Self {
            supports_pause: false,
            summary_type: None,
            controls: Default::default(),
            name: name.to_owned(),
            aliases: aliases.iter().map(|alias| (*alias).to_owned()).collect(),
            description: None,
            details: None,
            arguments: Vec::new(),
            children: Vec::new(),
            contract: None,
            required_contexts: Vec::new(),
            navigation: None,
            transport: None,
            pipeline_text: None,
            stream_flag: None,
            stream_output: None,
            stream_input_control: None,
            stream_end_control: None,
        }
    }

    pub fn spellings(&self) -> impl Iterator<Item = &str> {
        std::iter::once(self.name.as_str()).chain(self.aliases.iter().map(String::as_str))
    }

    pub fn child(&self, spelling: &str) -> Option<&Self> {
        self.children
            .iter()
            .find(|c| c.spellings().any(|s| s == spelling))
    }

    /// Walk the configured schema, including dynamically mounted families.
    /// Leaves without a registered implementation remain visible as unavailable.
    pub fn reflect<T: Facet<'static>>(
        &mut self,
        schema: &Schema,
        types: &mut TypeGraph,
    ) -> Result<()> {
        let mut pending = vec![(schema.args(), Some(T::SHAPE), self)];
        while let Some((level, parent, command)) = pending.pop() {
            command.arguments = level
                .args()
                .into_iter()
                .map(|(_, arg)| {
                    let mut flags = arg
                        .long_flag_names()
                        .map(|name| format!("--{name}"))
                        .collect::<Vec<_>>();
                    if let Some(short) = arg.kind().short() {
                        flags.push(format!("-{short}"));
                    }
                    let value = arg.value().inner_if_option();
                    Argument {
                        name: arg.name().to_owned(),
                        flags,
                        value_type: value.type_identifier().to_owned(),
                        label: arg.label().map(str::to_owned),
                        accepted_values: value.enum_variants().unwrap_or_default().to_vec(),
                        required: arg.required(),
                        repeatable: arg.multiple(),
                        counted: arg.kind().is_counted(),
                        has_default: arg.default().is_some(),
                        shell_default: None,
                        sensitive: parent.is_some_and(|shape| Self::sensitive(shape, arg.name())),
                        description: arg.docs().summary().map(str::to_owned),
                        details: arg.docs().details().map(str::to_owned),
                    }
                })
                .collect();
            let mut levels = Vec::new();
            for sub in level.subcommands().values() {
                let mut child = Self::new(sub.cli_name(), &[]);
                child.aliases = sub.aliases().to_vec();
                child.aliases.extend(sub.short().map(|s| s.to_string()));
                child.description = sub.docs().summary().map(str::to_owned);
                child.details = sub.docs().details().map(str::to_owned);
                let shape = sub.mounted_shape().or_else(|| {
                    Self::payload(
                        parent?,
                        level.subcommand_field_name()?,
                        sub.effective_name(),
                    )
                });
                if let Some(args) = shape {
                    if let Some(op) = RegisteredOperation::for_shape(args)? {
                        child.contract = Some(Contract::linked(types, op)?);
                    } else if !sub.args().has_subcommands() {
                        child.contract = Some(Contract {
                            input: types.export(args)?,
                            output: Output::Unavailable,
                            effects: Vec::new(),
                        });
                    }
                }
                levels.push((sub.args(), shape));
                command.children.push(child);
            }
            pending.extend(
                levels
                    .into_iter()
                    .zip(&mut command.children)
                    .map(|((args, shape), child)| (args, shape, child)),
            );
        }
        Ok(())
    }

    fn sensitive(shape: &'static Shape, name: &str) -> bool {
        let Type::User(UserType::Struct(record)) = shape.ty else {
            return false;
        };
        record.fields.iter().any(|field| {
            if field.is_flattened() {
                Self::sensitive(field.shape(), name)
            } else {
                field.is_sensitive() && (field.name == name || field.effective_name() == name)
            }
        })
    }

    fn payload(parent: &'static Shape, field: &str, name: &str) -> Option<&'static Shape> {
        let Type::User(UserType::Struct(args)) = parent.ty else {
            return None;
        };
        let shape = args
            .fields
            .iter()
            .find(|f| f.name == field || f.effective_name() == field)?
            .shape();
        let shape = match shape.def {
            Def::Option(o) => o.t(),
            _ => shape,
        };
        let Type::User(UserType::Enum(commands)) = shape.ty else {
            return None;
        };
        let variant = commands
            .variants
            .iter()
            .find(|v| v.effective_name() == name)?;
        let [payload] = variant.data.fields else {
            return None;
        };
        Some(payload.shape())
    }
}
