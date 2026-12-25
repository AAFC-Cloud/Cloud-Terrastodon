use crate::GlobalArgs;

/// The consumer owns its root schema and command dispatch.
///
/// Return the same shared global-arguments field that your Figue schema flattens.
/// App adds Figue's builtin flags around this schema when parsing, then passes
/// only your CLI to the handler. Do not declare a second builtin field.
pub trait ApplicationCli: facet::Facet<'static> {
    fn global_args(&self) -> &GlobalArgs;

    /// Decode the merged Figue configuration value into this root CLI.
    ///
    /// Root CLIs that flatten [`GlobalArgs`] alongside a subcommand enum can
    /// override this to decode the subcommand enum directly outside Facet's
    /// deferred flatten mode so container-proxy validation failures propagate
    /// their original error instead of an uninitialized-field error.
    fn decode_config_value(
        value: &figue::ConfigValue,
    ) -> Result<Self, figue::ConfigValueDeserializeError>
    where
        Self: Sized,
    {
        figue::from_config_value::<crate::app_cli::AppCli<Self>>(value).map(|app| app.cli)
    }
}
