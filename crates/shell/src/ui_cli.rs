use crate::AgentShellCommand;
use crate::UiLocaleArgs;
use crate::UiLocaleCommand;
use crate::UiLocaleSetArgs;
use crate::UiShowArgs;
use crate::UiSurfaceArgs;
use crate::UiSurfaceCommand;
use crate::UiSurfaceSetArgs;
use crate::UiThemeArgs;
use crate::UiThemeCommand;
use crate::UiThemeSetArgs;
use crate::WindowAction;
use cloud_terrastodon_app::CliOutput;
use cloud_terrastodon_execution::CloudTerrastodonExecutor;
use cloud_terrastodon_execution::ExecutionOrigin;
use eyre::Result;
use eyre::ensure;
use facet::Facet;
use facet_value::VObject;
use facet_value::Value;
use facet_value::value;
use teamy_cancellation::CancellationScope;

/// Inspect and customize Cloud Terrastodon's UI theme, locale, and action surfaces.
#[derive(Debug, Facet)]
pub struct UiArgs {
    #[facet(figue::subcommand)]
    pub command: UiCommand,
}

#[derive(Debug, Facet)]
#[repr(u8)]
pub enum UiCommand {
    /// Inspect the active window's UI appearance preferences.
    Show(UiShowArgs),
    /// Configure Light, Dark, or System UI theme globally or per window.
    Theme(UiThemeArgs),
    /// Configure UI display language (`en` or `fr`) across Global, Window, or Tab scopes.
    Locale(UiLocaleArgs),
    /// Configure visibility for declarative chrome and chat-bubble actions.
    Surface(UiSurfaceArgs),
}

cloud_terrastodon_registry::register_thing!(UiArgs);

impl UiArgs {
    pub(crate) fn prepare(&self) -> Result<&'static AgentShellCommand> {
        match &self.command {
            UiCommand::Show(args) => AgentShellCommand::for_args(args),
            UiCommand::Theme(args) => args.prepare(),
            UiCommand::Locale(args) => args.prepare(),
            UiCommand::Surface(args) => args.prepare(),
        }
    }

    pub(crate) fn static_source_shape(&self) -> &'static facet::Shape {
        String::SHAPE
    }

    /// Execute from the top-level CLI entrypoint.
    pub async fn invoke(self, executor: &CloudTerrastodonExecutor) -> Result<CliOutput> {
        self.invoke_with_origin(executor.origin(), executor.cancellation())
            .await
    }

    pub(crate) async fn invoke_with_origin(
        self,
        origin: ExecutionOrigin,
        _scope: &CancellationScope,
    ) -> Result<CliOutput> {
        let (requested_pid, patch_json) = self.build_request()?;
        let pid = if origin == ExecutionOrigin::Agent {
            ensure!(
                requested_pid.is_none(),
                "An agent can only customize its own window"
            );
            Some(std::process::id())
        } else {
            requested_pid
        };
        let output =
            crate::agent_window::request(pid, WindowAction::UiPreferences { patch_json }, None)
                .await?;
        Ok(crate::AgentPromptShowArgs::output(output))
    }

    fn build_request(self) -> Result<(Option<u32>, Option<String>)> {
        match self.command {
            UiCommand::Show(args) => Ok((args.pid, None)),
            UiCommand::Theme(UiThemeArgs {
                command: UiThemeCommand::Set(args),
            }) => {
                let patch = build_theme_patch(&args)?;
                Ok((args.pid, Some(facet_json::to_string(&patch)?)))
            }
            UiCommand::Locale(UiLocaleArgs {
                command: UiLocaleCommand::Set(args),
            }) => {
                let patch = build_locale_patch(&args)?;
                Ok((args.pid, Some(facet_json::to_string(&patch)?)))
            }
            UiCommand::Surface(UiSurfaceArgs {
                command: UiSurfaceCommand::Set(args),
            }) => {
                let patch = build_surface_patch(&args)?;
                Ok((args.pid, Some(facet_json::to_string(&patch)?)))
            }
        }
    }
}

fn parse_theme_variant(raw: &str) -> Result<&'static str> {
    match raw.trim().to_ascii_lowercase().as_str() {
        "light" => Ok("Light"),
        "dark" => Ok("Dark"),
        "system" | "auto" => Ok("System"),
        other => Err(eyre::eyre!(
            "Unknown theme {other:?}; expected light, dark, or system"
        )),
    }
}

fn parse_locale_variant(raw: &str) -> Result<&'static str> {
    match raw.trim().to_ascii_lowercase().as_str() {
        "en" | "en-us" | "en-ca" | "en-gb" | "english" => Ok("En"),
        "fr" | "fr-ca" | "fr-fr" | "french" | "francais" | "français" => Ok("Fr"),
        other => Err(eyre::eyre!("Unknown locale {other:?}; expected en or fr")),
    }
}

fn parse_visibility_variant(raw: &str) -> Result<&'static str> {
    match raw.trim().to_ascii_lowercase().as_str() {
        "always" => Ok("Always"),
        "on-hover" | "on_hover" | "hover" => Ok("OnHover"),
        "menu-only" | "menu_only" | "menu" => Ok("MenuOnly"),
        "hidden" | "hide" | "off" => Ok("Hidden"),
        other => Err(eyre::eyre!(
            "Unknown visibility {other:?}; expected always, on-hover, menu-only, or hidden"
        )),
    }
}

fn inheritance_value(inherit: bool, variant: Option<&'static str>) -> Result<Value> {
    if inherit {
        ensure!(
            variant.is_none(),
            "--inherit cannot be combined with an explicit override value"
        );
        Ok(Value::from("Inherit"))
    } else {
        let variant = variant.ok_or_else(|| {
            eyre::eyre!("An explicit value is required unless --inherit is specified")
        })?;
        Ok(value!({ "Override": variant }))
    }
}

fn build_theme_patch(args: &UiThemeSetArgs) -> Result<Value> {
    let variant = args.theme.as_deref().map(parse_theme_variant).transpose()?;
    let mut patch = VObject::new();
    if let Some(window_id) = args.window_id {
        let entry = inheritance_value(args.inherit, variant)?;
        patch.insert("window_theme", value!([window_id, entry]));
    } else {
        ensure!(
            !args.inherit,
            "--inherit requires --window-id for theme overrides"
        );
        let variant =
            variant.ok_or_else(|| eyre::eyre!("theme set requires light, dark, or system"))?;
        patch.insert("theme", Value::from(variant));
    }
    Ok(patch.into())
}

fn build_locale_patch(args: &UiLocaleSetArgs) -> Result<Value> {
    ensure!(
        args.window_id.is_none() || args.tab_id.is_none(),
        "--window-id and --tab-id cannot be combined"
    );
    let variant = args
        .locale
        .as_deref()
        .map(parse_locale_variant)
        .transpose()?;
    let mut patch = VObject::new();
    if let Some(tab_id) = args.tab_id {
        let entry = inheritance_value(args.inherit, variant)?;
        patch.insert("tab_locale", value!([tab_id, entry]));
    } else if let Some(window_id) = args.window_id {
        let entry = inheritance_value(args.inherit, variant)?;
        patch.insert("window_locale", value!([window_id, entry]));
    } else {
        ensure!(
            !args.inherit,
            "--inherit requires --window-id or --tab-id for locale overrides"
        );
        let variant = variant.ok_or_else(|| eyre::eyre!("locale set requires en or fr"))?;
        patch.insert("locale", Value::from(variant));
    }
    Ok(patch.into())
}

fn build_surface_patch(args: &UiSurfaceSetArgs) -> Result<Value> {
    ensure!(
        args.window_id.is_none() || args.tab_id.is_none(),
        "--window-id and --tab-id cannot be combined"
    );
    let action = args.action.trim().to_ascii_lowercase().replace('_', "-");
    ensure!(!action.is_empty(), "action key must not be empty");
    let variant = args
        .visibility
        .as_deref()
        .map(parse_visibility_variant)
        .transpose()?;
    let mut patch = VObject::new();
    if let Some(tab_id) = args.tab_id {
        let entry = inheritance_value(args.inherit, variant)?;
        patch.insert("tab_surface_visibility", value!([[tab_id, action, entry]]));
    } else if let Some(window_id) = args.window_id {
        let entry = inheritance_value(args.inherit, variant)?;
        patch.insert(
            "window_surface_visibility",
            value!([[window_id, action, entry]]),
        );
    } else {
        ensure!(
            !args.inherit,
            "--inherit requires --window-id or --tab-id for surface overrides"
        );
        let variant = variant.ok_or_else(|| {
            eyre::eyre!("surface set requires always, on-hover, menu-only, or hidden")
        })?;
        let mut map = VObject::new();
        map.insert(action.as_str(), Value::from(variant));
        patch.insert("surface_visibility", Value::from(map));
    }
    Ok(patch.into())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_typed_ui_subcommands_and_builds_valid_patches() -> Result<()> {
        let parsed: UiArgs = figue::from_slice(&["theme", "set", "dark"])
            .into_result()?
            .value;
        let (pid, patch) = parsed.build_request()?;
        assert_eq!(pid, None);
        assert_eq!(patch.as_deref(), Some(r#"{"theme":"Dark"}"#));

        let parsed: UiArgs = figue::from_slice(&["theme", "set", "--window-id", "2", "--inherit"])
            .into_result()?
            .value;
        let (_, patch) = parsed.build_request()?;
        assert_eq!(patch.as_deref(), Some(r#"{"window_theme":[2,"Inherit"]}"#));

        let parsed: UiArgs = figue::from_slice(&["locale", "set", "fr", "--tab-id", "7"])
            .into_result()?
            .value;
        let (_, patch) = parsed.build_request()?;
        assert_eq!(
            patch.as_deref(),
            Some(r#"{"tab_locale":[7,{"Override":"Fr"}]}"#)
        );

        let parsed: UiArgs = figue::from_slice(&["surface", "set", "chat.resend", "always"])
            .into_result()?
            .value;
        let (_, patch) = parsed.build_request()?;
        assert_eq!(
            patch.as_deref(),
            Some(r#"{"surface_visibility":{"chat.resend":"Always"}}"#)
        );
        Ok(())
    }

    #[tokio::test]
    async fn agents_cannot_target_other_window_pids() -> Result<()> {
        teamy_cancellation::CancellationToken::new()
            .with_async_scope(async |scope| {
                let args = UiArgs {
                    command: UiCommand::Show(UiShowArgs { pid: Some(99999) }),
                };
                let error = args
                    .invoke_with_origin(ExecutionOrigin::Agent, &scope)
                    .await
                    .unwrap_err();
                assert!(
                    error.to_string().contains("its own window"),
                    "unexpected error: {error}"
                );
                eyre::Ok(())
            })
            .await
    }
}
