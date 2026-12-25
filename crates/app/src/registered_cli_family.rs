use crate::ApplicationCli;
use crate::CliFamily;
use crate::CliFamilyFuture;
use crate::ParsedCli;
use crate::ParsedCliFamily;
use cloud_terrastodon_execution::CloudTerrastodonExecutor;
use cloud_terrastodon_registry::SharedFacetValue;
use cloud_terrastodon_registry::Thing;
use cloud_terrastodon_registry::registered_contracts;
use eyre::Result;
use eyre::ensure;
use eyre::eyre;
use facet::Facet;
use facet::Shape;
use facet_reflect::Peek;
use figue::ConfigValue;
use figue::ConfigValueDeserializeError;
use figue::Schema;
use std::collections::HashSet;
use std::sync::LazyLock;

/// A top-level mount and invocation adapter for a typed Figue command group.
pub struct RegisteredCliFamily {
    pub name: &'static str,
    pub aliases: &'static [&'static str],
    shape: &'static Shape,
    invoke: for<'a> fn(Peek<'a, 'static>, &'a CloudTerrastodonExecutor) -> CliFamilyFuture<'a>,
    decode: fn(&ConfigValue) -> Result<Box<dyn SharedFacetValue>, ConfigValueDeserializeError>,
}

impl RegisteredCliFamily {
    pub const fn of<T: CliFamily + Facet<'static> + Send + Sync + 'static>(
        name: &'static str,
        aliases: &'static [&'static str],
    ) -> Self {
        Self {
            name,
            aliases,
            shape: T::SHAPE,
            invoke: |args, executor| match args.get::<T>() {
                Ok(args) => args.invoke_family(executor),
                Err(error) => {
                    let error = eyre::Report::from(error);
                    Box::pin(async move { Err(error) })
                }
            },
            decode: |value| Ok(Box::new(figue::from_config_value::<T>(value)?)),
        }
    }

    pub fn catalogue() -> Result<&'static [(&'static Thing, &'static Self)]> {
        static CATALOGUE: LazyLock<Result<Vec<(&Thing, &RegisteredCliFamily)>>> =
            LazyLock::new(|| {
                let mut entries =
                    registered_contracts::<RegisteredCliFamily>().collect::<Result<Vec<_>>>()?;
                let mut names = HashSet::new();
                let mut subjects = HashSet::new();
                for (thing, family) in &entries {
                    ensure!(
                        thing.shape.is_shape(family.shape),
                        "CLI mount {:?} binds {}, but its registration targets {thing}",
                        family.name,
                        cloud_terrastodon_registry::describe_shape(family.shape),
                    );
                    ensure!(
                        subjects.insert(thing.shape),
                        "CLI family {thing} has multiple mounts"
                    );
                    for spelling in
                        std::iter::once(family.name).chain(family.aliases.iter().copied())
                    {
                        ensure!(
                            names.insert(spelling),
                            "duplicate top-level CLI mount {spelling:?}"
                        );
                    }
                }
                entries.sort_unstable_by_key(|(_, family)| family.name);
                Ok(entries)
            });
        CATALOGUE.as_deref().map_err(|error| eyre!("{error:#}"))
    }

    /// Extend the application's optional top-level subcommand field.
    pub fn mount(schema: &mut Schema) -> Result<&'static [(&'static Thing, &'static Self)]> {
        let families = Self::catalogue()?;
        for (thing, family) in families {
            schema.mount_top_level(family.name, family.aliases, thing.shape)?;
        }
        Ok(families)
    }

    pub(crate) fn invoke<'a>(
        &self,
        args: Peek<'a, 'static>,
        executor: &'a CloudTerrastodonExecutor,
    ) -> CliFamilyFuture<'a> {
        (self.invoke)(args, executor)
    }

    /// Decode a composed schema with separate typed arguments for a selected mount.
    pub fn decode_root<T: Facet<'static>>(
        value: &ConfigValue,
        command_field: Option<&str>,
        families: &[(&Thing, &'static Self)],
    ) -> Result<ParsedCli<T>, ConfigValueDeserializeError> {
        Self::decode_root_with(value, command_field, families, figue::from_config_value)
    }

    pub(crate) fn decode_application_root<C: ApplicationCli>(
        value: &ConfigValue,
        command_field: Option<&str>,
        families: &[(&Thing, &'static Self)],
    ) -> Result<ParsedCli<C>, ConfigValueDeserializeError> {
        Self::decode_root_with(value, command_field, families, C::decode_config_value)
    }

    fn decode_root_with<T>(
        value: &ConfigValue,
        command_field: Option<&str>,
        families: &[(&Thing, &'static Self)],
        decode_host: impl FnOnce(&ConfigValue) -> Result<T, ConfigValueDeserializeError>,
    ) -> Result<ParsedCli<T>, ConfigValueDeserializeError> {
        if let ConfigValue::Object(root) = value
            && let Some(field) = command_field
            && let Some(ConfigValue::Enum(selected)) = root.value.get(field)
            && let Some((_, family)) = families
                .iter()
                .find(|(_, family)| family.name == selected.value.variant)
        {
            let mut host = root.clone();
            host.value.shift_remove(field);
            let host = decode_host(&ConfigValue::Object(host))?;
            let mut args = root.clone();
            args.value = selected.value.fields.clone();
            args.span = selected.span;
            args.provenance = selected.provenance.clone();
            let args = (family.decode)(&ConfigValue::Object(args))?;
            return Ok(ParsedCli {
                host,
                family: Some(ParsedCliFamily::new(family, args)),
            });
        }
        Ok(ParsedCli {
            host: decode_host(value)?,
            family: None,
        })
    }
}

/// Mount an independently registered CLI family at the application's Figue root.
#[macro_export]
macro_rules! register_cli_family {
    ($args:ty, $name:expr, $aliases:expr $(,)?) => {
        const _: () = {
            #[$crate::__linkme::distributed_slice($crate::__registry::CONTRACT_REGISTRATION_POINTS)]
            #[linkme(crate = $crate::__linkme)]
            static CLI_FAMILY: $crate::__registry::ContractRegistration =
                $crate::__registry::ContractRegistration::of::<$args, _>(
                    &$crate::RegisteredCliFamily::of::<$args>($name, $aliases),
                    $crate::__registry::RegistrationSite::new(::core::file!(), ::core::line!()),
                );
        };
    };
}
