use crate::shell_help_argument::ShellHelpArgument;
use eyre::Result;
use eyre::WrapErr;
use eyre::bail;
use eyre::ensure;
use facet::Facet;
use std::time::Duration;

/// Shell-stage global arguments accepted by every stage in a Cloud Terrastodon shell pipeline.
///
/// Separate from the CLI host's [`cloud_terrastodon_app::GlobalArgs`], this narrow
/// contract exposes only per-stage cooperative cancellation controls so shell
/// expressions never inherit host logging, output-format, or debug flags.
#[derive(Debug, Clone, Default, PartialEq, Eq, Facet)]
#[facet(rename_all = "kebab-case")]
pub struct ShellStageGlobalArgs {
    /// Request cooperative cancellation after the named tracing span, log message,
    /// or `file:line` location is encountered inside this stage.
    #[facet(rename = "stop-after", default, figue::named, figue::label = "PATTERN")]
    pub stop_after: Option<String>,

    /// Request cooperative cancellation after a human-readable duration, such as `2s`,
    /// `500ms`, or `1m`. Clamped monotonically by any tighter active host permit timeout.
    #[facet(default, figue::named, figue::label = "DURATION")]
    pub stop_after_duration: Option<String>,
}

impl ShellStageGlobalArgs {
    /// Whether no per-stage cancellation flags were supplied.
    pub fn is_empty(&self) -> bool {
        self.stop_after.is_none() && self.stop_after_duration.is_none()
    }

    /// Parse the configured `--stop-after-duration` into a [`Duration`].
    pub fn parsed_duration(&self) -> Result<Option<Duration>> {
        self.stop_after_duration
            .as_deref()
            .map(|raw| {
                humantime::parse_duration(raw).wrap_err_with(|| {
                    format!(
                        "invalid --stop-after-duration value `{raw}` (expected a humantime duration such as `2s`, `500ms`, or `1m`)"
                    )
                })
            })
            .transpose()
    }

    /// Extract and validate per-stage global flags appearing before `--`, removing
    /// them from `args` so leaf command schemas only receive their own flags.
    pub(crate) fn extract_from_args(args: &mut Vec<String>) -> Result<Self> {
        let mut extracted = Self::default();
        let mut remaining = Vec::with_capacity(args.len());
        let mut index = 0;
        let mut after_double_dash = false;

        while index < args.len() {
            let token = &args[index];
            if after_double_dash {
                remaining.push(token.clone());
                index += 1;
                continue;
            }
            if token == "--" {
                after_double_dash = true;
                remaining.push(token.clone());
                index += 1;
                continue;
            }
            if token == "--stop-after-duration" {
                ensure!(
                    extracted.stop_after_duration.is_none(),
                    "--stop-after-duration may only be specified once per shell stage"
                );
                let Some(value) = args.get(index + 1) else {
                    bail!(
                        "--stop-after-duration requires a duration value such as `2s` or `500ms`"
                    );
                };
                ensure!(
                    !value.trim().is_empty(),
                    "--stop-after-duration requires a non-empty duration value"
                );
                extracted.stop_after_duration = Some(value.clone());
                index += 2;
                continue;
            }
            if let Some(value) = token.strip_prefix("--stop-after-duration=") {
                ensure!(
                    extracted.stop_after_duration.is_none(),
                    "--stop-after-duration may only be specified once per shell stage"
                );
                ensure!(
                    !value.trim().is_empty(),
                    "--stop-after-duration requires a non-empty duration value"
                );
                extracted.stop_after_duration = Some(value.to_owned());
                index += 1;
                continue;
            }
            if token == "--stop-after" {
                ensure!(
                    extracted.stop_after.is_none(),
                    "--stop-after may only be specified once per shell stage"
                );
                let Some(value) = args.get(index + 1) else {
                    bail!(
                        "--stop-after requires a tracing span name, log message, or `file:line` location"
                    );
                };
                ensure!(
                    !value.trim().is_empty(),
                    "--stop-after requires a non-empty tracing span name, log message, or `file:line` location"
                );
                extracted.stop_after = Some(value.clone());
                index += 2;
                continue;
            }
            if let Some(value) = token.strip_prefix("--stop-after=") {
                ensure!(
                    extracted.stop_after.is_none(),
                    "--stop-after may only be specified once per shell stage"
                );
                ensure!(
                    !value.trim().is_empty(),
                    "--stop-after requires a non-empty tracing span name, log message, or `file:line` location"
                );
                extracted.stop_after = Some(value.to_owned());
                index += 1;
                continue;
            }
            remaining.push(token.clone());
            index += 1;
        }

        // Validate duration eagerly during parsing / preflight.
        let _ = extracted.parsed_duration()?;
        *args = remaining;
        Ok(extracted)
    }

    /// Human-readable review notes describing active per-stage cancellation bounds.
    pub fn notes(&self) -> Vec<String> {
        let mut notes = Vec::new();
        if let Some(duration) = &self.stop_after_duration {
            notes.push(format!("Stop after duration: {duration}"));
        }
        if let Some(pattern) = &self.stop_after {
            notes.push(format!("Stop after tracing match: `{pattern}`"));
        }
        notes
    }

    /// Derive [`ShellHelpArgument`] entries from this type's Figue schema.
    pub(crate) fn help_arguments() -> Result<Vec<ShellHelpArgument>> {
        let config = figue::builder::<Self>()?.build();
        Ok(config
            .schema
            .args()
            .args()
            .into_iter()
            .map(|(_, argument)| {
                let mut flags = argument
                    .long_flag_names()
                    .map(|name| format!("--{name}"))
                    .collect::<Vec<_>>();
                if let Some(short) = argument.kind().short() {
                    flags.push(format!("-{short}"));
                }
                let value = argument.value().inner_if_option();
                ShellHelpArgument {
                    name: argument.name().to_owned(),
                    flags,
                    value_type: value.type_identifier().to_owned(),
                    label: argument.label().map(str::to_owned),
                    accepted_values: value.enum_variants().unwrap_or_default().to_vec(),
                    required: argument.required(),
                    repeatable: argument.multiple(),
                    counted: argument.kind().is_counted(),
                    has_default: argument.default().is_some(),
                    shell_default: None,
                    sensitive: false,
                    description: argument.docs().summary().map(str::to_owned),
                    details: argument.docs().details().map(str::to_owned),
                }
            })
            .collect())
    }
}

cloud_terrastodon_registry::register_thing!(ShellStageGlobalArgs);

#[cfg(test)]
mod tests {
    use super::ShellStageGlobalArgs;
    use std::time::Duration;

    #[test]
    fn extracts_flags_before_double_dash_and_preserves_positional_tokens() {
        let mut args = vec![
            "echo".to_owned(),
            "--stop-after-duration".to_owned(),
            "2s".to_owned(),
            "--stop-after=checkpoint".to_owned(),
            "--".to_owned(),
            "--stop-after-duration".to_owned(),
            "literal".to_owned(),
        ];
        let parsed = ShellStageGlobalArgs::extract_from_args(&mut args).unwrap();
        assert_eq!(parsed.stop_after_duration.as_deref(), Some("2s"));
        assert_eq!(
            parsed.parsed_duration().unwrap(),
            Some(Duration::from_secs(2))
        );
        assert_eq!(parsed.stop_after.as_deref(), Some("checkpoint"));
        assert_eq!(args, ["echo", "--", "--stop-after-duration", "literal"]);
    }

    #[test]
    fn rejects_invalid_durations_empty_patterns_and_duplicates() {
        let mut bad_duration = vec![
            "echo".to_owned(),
            "--stop-after-duration".to_owned(),
            "not-a-duration".to_owned(),
        ];
        assert!(
            ShellStageGlobalArgs::extract_from_args(&mut bad_duration)
                .unwrap_err()
                .to_string()
                .contains("invalid --stop-after-duration")
        );

        let mut empty_pattern = vec!["echo".to_owned(), "--stop-after=".to_owned()];
        assert!(
            ShellStageGlobalArgs::extract_from_args(&mut empty_pattern)
                .unwrap_err()
                .to_string()
                .contains("--stop-after requires a non-empty")
        );

        let mut duplicate = vec![
            "echo".to_owned(),
            "--stop-after-duration=1s".to_owned(),
            "--stop-after-duration=2s".to_owned(),
        ];
        assert!(
            ShellStageGlobalArgs::extract_from_args(&mut duplicate)
                .unwrap_err()
                .to_string()
                .contains("only be specified once")
        );
    }

    #[test]
    fn derives_help_arguments_from_figue_schema() {
        let args = ShellStageGlobalArgs::help_arguments().unwrap();
        let flags: Vec<&str> = args
            .iter()
            .flat_map(|arg| arg.flags.iter().map(String::as_str))
            .collect();
        assert!(flags.contains(&"--stop-after"));
        assert!(flags.contains(&"--stop-after-duration"));
    }
}
