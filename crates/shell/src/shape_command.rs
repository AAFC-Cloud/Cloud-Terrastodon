use crate::AgentShellCommand;
use crate::shape_list_command::ShapeListCommand;
use crate::shape_show_command::ShapeShowCommand;
use cloud_terrastodon_registry::RegisteredShape;
use eyre::Result;
use eyre::ensure;
use eyre::eyre;
use facet::Facet;

/// Inspect Facet types. Omit the subcommand to use `shape show`.
#[derive(Facet)]
pub struct ShapeCommand {
    #[facet(figue::subcommand)]
    pub command: ShapeSubcommand,
}

#[derive(Facet)]
#[repr(u8)]
pub enum ShapeSubcommand {
    /// Describe a registered type or the preceding pipeline's result type.
    Show(ShapeShowCommand),
    /// List the Facet shapes available in the linked registry.
    List(ShapeListCommand),
}

impl ShapeCommand {
    pub(crate) const SHOW_ALIASES: [&str; 2] = ["shape", "describe"];

    pub(crate) fn defaults_to_show(name: &str, next: Option<&str>) -> bool {
        Self::SHOW_ALIASES.contains(&name)
            && next.is_none_or(|word| !matches!(word, "show" | "list" | "help" | "--help" | "-h"))
    }

    /// Detect `--shape` or `--shape=<DEPTH>` before `--` in stage arguments.
    ///
    /// Returns `Ok(None)` when `--help` / `-h` is also present so help retains
    /// precedence, matching Figue's CLI driver.
    pub(crate) fn parse_shape_flag(args: &[String]) -> Result<Option<usize>> {
        let mut depth = None;
        for arg in args {
            if arg == "--" {
                break;
            }
            if matches!(arg.as_str(), "--help" | "-h") {
                return Ok(None);
            }
            if arg == "--shape" {
                depth = Some(figue::DEFAULT_SHAPE_DEPTH);
            } else if let Some(raw) = arg.strip_prefix("--shape=") {
                let parsed: usize = raw.parse().map_err(|_| {
                    eyre!(
                        "invalid depth '{raw}' for --shape: expected a positive integer (e.g. --shape=2)"
                    )
                })?;
                ensure!(
                    parsed >= 1,
                    "invalid depth '{raw}' for --shape: depth must be at least 1"
                );
                depth = Some(parsed);
            }
        }
        Ok(depth)
    }

    /// Build canonical `shape show <QUALIFIED> --depth <N>` arguments for a command's
    /// declared output shape, returning a clear error when none is declared.
    pub(crate) fn rewrite_command_shape(
        command: &AgentShellCommand,
        depth: usize,
        position: usize,
    ) -> Result<Vec<String>> {
        ensure!(
            position == 1,
            "Use `| shape` to inspect a pipeline's output shape, or run `{} --shape` on its own",
            command.name
        );
        let output_shape = command
            .registration
            .output_shape
            .filter(|shape| !shape.is_shape(<()>::SHAPE))
            .or_else(|| {
                cloud_terrastodon_app::resolve_command_output_shape(command.registration.shape)
            })
            .ok_or_else(|| eyre!("`{}` does not declare an output shape", command.name))?;
        let target = RegisteredShape::from_shape(output_shape).qualified_name();
        Ok(vec![
            "shape".to_owned(),
            "show".to_owned(),
            target,
            "--depth".to_owned(),
            depth.to_string(),
        ])
    }
}

cloud_terrastodon_registry::register_thing!(ShapeCommand);

#[cfg(test)]
mod tests {
    use super::*;
    use crate::CloudTerrastodonShellExpression;
    use crate::ShellShapeType;
    use cloud_terrastodon_cache::WorkCache;
    use cloud_terrastodon_execution::AnonymousAuthenticationProvider;
    use cloud_terrastodon_execution::CloudTerrastodonExecutor;
    use std::sync::Arc;
    use teamy_cancellation::CancellationToken;

    #[test]
    fn parse_shape_flag_handles_depth_precedence_and_separator() -> Result<()> {
        let args = |items: &[&str]| {
            items
                .iter()
                .map(|item| (*item).to_owned())
                .collect::<Vec<_>>()
        };
        assert_eq!(
            ShapeCommand::parse_shape_flag(&args(&["--shape"]))?,
            Some(2)
        );
        assert_eq!(
            ShapeCommand::parse_shape_flag(&args(&["--shape=3"]))?,
            Some(3)
        );
        assert_eq!(
            ShapeCommand::parse_shape_flag(&args(&["--shape", "--help"]))?,
            None
        );
        assert_eq!(
            ShapeCommand::parse_shape_flag(&args(&["--", "--shape"]))?,
            None
        );
        assert!(ShapeCommand::parse_shape_flag(&args(&["--shape=0"])).is_err());
        assert!(ShapeCommand::parse_shape_flag(&args(&["--shape=abc"])).is_err());
        Ok(())
    }

    #[tokio::test]
    async fn shell_command_shape_flag_evaluates_offline_as_read_only_inspection() -> Result<()> {
        let review = "account list --shape=3"
            .parse::<CloudTerrastodonShellExpression>()?
            .review_read_only()?;
        assert_eq!(review.len(), 1);
        assert_eq!(review[0].command, "shape show");

        let expr: CloudTerrastodonShellExpression = "account list --shape=3".parse()?;
        let rendered = CancellationToken::new()
            .with_async_scope(async |scope| {
                let executor = CloudTerrastodonExecutor::new(
                    WorkCache::temporary()?,
                    Arc::new(AnonymousAuthenticationProvider),
                    scope,
                );
                let output = expr
                    .prepare_read_only(&executor, None)
                    .await?
                    .invoke(&executor)
                    .await?;
                let types = output.peek_facet().unwrap().get::<Vec<ShellShapeType>>()?;
                assert!(
                    types
                        .iter()
                        .any(|ty| ty.type_name.contains("CloudTerrastodonAccount")),
                    "expected account output shape, got {:?}",
                    types.iter().map(|ty| &ty.type_name).collect::<Vec<_>>()
                );
                eyre::Ok(())
            })
            .await;
        rendered?;

        let group_err = "account --shape"
            .parse::<CloudTerrastodonShellExpression>()
            .err()
            .expect("command group --shape should report undeclared shape");
        assert!(
            format!("{group_err:#}").contains("is a command group"),
            "{group_err:#}"
        );

        let piped_err = "echo hi | account list --shape"
            .parse::<CloudTerrastodonShellExpression>()
            .err()
            .expect("non-first stage --shape should direct caller to `| shape`");
        assert!(
            format!("{piped_err:#}").contains("| shape"),
            "{piped_err:#}"
        );

        let literal: CloudTerrastodonShellExpression = "echo -- --shape".parse()?;
        assert_eq!(literal.review_read_only()?[0].command, "echo");
        Ok(())
    }
}
