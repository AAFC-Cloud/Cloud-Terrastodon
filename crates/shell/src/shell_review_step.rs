use crate::AgentShellCommand;
use crate::AgentShellStage;
use crate::CloudTerrastodonShellExpression;
use crate::ShapeCommand;
use crate::ShellCommand;
use crate::ShellStageGlobalArgs;
use crate::for_each_command::ForEachCommand;
use crate::foreign_invocation::ForeignInvocation;
use crate::planned_pipeline::PlannedPipeline;
use crate::shell_pipeline_stage::ShellPipelineStage;
use crate::shell_token::ShellToken;
use eyre::Result;
use eyre::eyre;
use std::sync::Arc;

/// A command in a row program or template, before any row exists. Unbound
/// arguments never become fake literal values or executable command lines.
pub(crate) enum ShellReviewStep {
    Concrete(Box<ShellPipelineStage>, Option<Arc<PlannedPipeline>>),
    Row(Box<AgentShellStage>, Vec<Vec<Self>>),
    Deferred(&'static AgentShellCommand),
    Provider(Box<AgentShellStage>),
}

impl ShellReviewStep {
    pub(crate) fn deferred(command: &'static AgentShellCommand) -> AgentShellStage {
        let mut stage = command.stage(command.name.clone(), Default::default(), None, None, None);
        // Binding a method label from a row cannot grant an unqualified call.
        stage.needs_pipeline_input = stage.is_call();
        stage
    }

    /// Each row field and each semicolon-delimited statement starts a fresh
    /// caller scope. Nested row operations inherit the current pipeline caller.
    pub(crate) fn template(tokens: &[ShellToken]) -> Result<Vec<Self>> {
        if tokens.iter().any(
            |token| matches!(token, ShellToken::Literal(s) if ForEachCommand::binding(s).is_some()),
        ) {
            let mut words = tokens
                .iter()
                .map(|token| match token {
                    ShellToken::Literal(word) | ShellToken::Array(word) => Ok(word.clone()),
                    _ => Err(eyre!(
                        "A for-each binding requires a fixed command with literal arguments"
                    )),
                })
                .collect::<Result<Vec<_>>>()?;
            if words.first().is_some_and(|word| word == "ct") {
                words.remove(0);
            }
            let globals = ShellStageGlobalArgs::extract_from_args(&mut words)?;
            if !words
                .iter()
                .any(|word| ForEachCommand::binding(word).is_some())
            {
                // Only a global argument was bound. The entire executable body
                // is concrete, including the condition and both branches.
                return Ok(vec![Self::Concrete(
                    Box::new(CloudTerrastodonShellExpression::parse_command(words, 1)?),
                    None,
                )]);
            }
            eyre::ensure!(
                !words
                    .iter()
                    .any(|word| ForEachCommand::binding(word) == Some("--each")),
                "for-each cannot supply an executable row program"
            );
            let Some(root) = words.first() else {
                eyre::bail!("Expected a fixed command before the for-each binding");
            };
            if let Some(snapshot) = crate::mod_catalogue::live_catalogue()? {
                if let Some(parsed) =
                    ForeignInvocation::resolve(&snapshot, &words, &words.join(" "), 1, &globals)?
                {
                    let mut stage = parsed.review(None, None)?;
                    // The placeholder is not an authorized argument value.
                    stage.canonical_arguments = None;
                    stage.arguments.clear();
                    return Ok(vec![Self::Provider(Box::new(stage))]);
                }
                snapshot.diagnose(root)?;
            }
            if ShapeCommand::defaults_to_show(root, words.get(1).map(String::as_str)) {
                words.insert(1, "show".into());
            }
            words[0] = ShellCommand::normalize_symbol(&words[0]).to_owned();
            let paths = AgentShellCommand::catalogue()
                .map_err(|error| eyre!("Resolving template command: {error:#}"))?;
            let command = paths
                .iter()
                .flat_map(|command| {
                    std::iter::once(&command.name)
                        .chain(&command.aliases)
                        .map(move |path| (path, command))
                })
                .filter_map(|(path, command)| {
                    let length = path.split_whitespace().count();
                    words
                        .iter()
                        .take(length)
                        .map(String::as_str)
                        .eq(path.split_whitespace())
                        .then_some((length, command))
                })
                .max_by_key(|(length, _)| *length)
                .map(|(_, command)| command)
                .ok_or_else(|| {
                    eyre!("Expected a fixed command path before the for-each binding")
                })?;
            return Ok(vec![Self::Deferred(command)]);
        }
        let expression =
            CloudTerrastodonShellExpression::from_tokens(tokens.iter().cloned().map(Ok))?;
        Ok(expression
            .commands
            .into_iter()
            .map(|s| Self::Concrete(Box::new(s), None))
            .collect())
    }
}

#[cfg(all(test, windows))]
mod tests {
    use super::*;
    use crate::with_display_catalogue;
    use cloud_terrastodon_ctmp::CTMP_VOX_TRANSPORT;
    use cloud_terrastodon_ctmp::Command;
    use cloud_terrastodon_ctmp::Contract;
    use cloud_terrastodon_ctmp::Manifest;
    use cloud_terrastodon_ctmp::ModDescriptor;
    use cloud_terrastodon_ctmp::Output;
    use cloud_terrastodon_ctmp::PROTOCOL;
    use cloud_terrastodon_ctmp::TypeGraph;
    use cloud_terrastodon_ctmp::digest;
    use cloud_terrastodon_mods::Build;
    use cloud_terrastodon_mods::Change;
    use cloud_terrastodon_mods::Origin;
    use cloud_terrastodon_mods::Store;
    use cloud_terrastodon_registry::Effect;
    use facet::Facet;
    use std::sync::Arc;

    #[derive(Facet)]
    struct Publish {
        #[facet(figue::positional)]
        text: String,
        #[facet(figue::named, default)]
        priority: u32,
    }

    #[test]
    fn review_follows_the_active_provider_contract_in_rows_and_templates() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let host = Build {
            digest: digest(b"test host"),
            origin: Origin::BuiltIn,
            manifest: Manifest {
                protocol: PROTOCOL,
                provider: "ct".into(),
                version: "1".into(),
                mods: vec![ModDescriptor {
                    id: "shell".into(),
                    commands: vec![Command::new("map", &[])],
                    things: Default::default(),
                }],
                dependencies: Default::default(),
            },
        };
        let shell = host.key("shell");
        let store = Store::new(dir.path().join("mods"), host)?;
        let mut descriptor = ModDescriptor::from_cli::<Publish>("publish", &[])?;
        let mut types = TypeGraph::new("publish");
        let command = &mut descriptor.commands[0];
        command.pipeline_text = Some("text".into());
        command.transport = Some(CTMP_VOX_TRANSPORT.into());
        command.contract = Some(Contract {
            input: types.export(Publish::SHAPE)?,
            output: Output::Unit,
            effects: vec![Effect::Write],
        });
        descriptor.things.extend(types.finish());
        // Exercise discovery and activation without launching the provider.
        let path = dir.path().join("publish.exe");
        std::fs::copy(std::env::current_exe()?, &path)?;
        Manifest {
            protocol: PROTOCOL,
            provider: "publisher".into(),
            version: "1".into(),
            mods: vec![descriptor],
            dependencies: Default::default(),
        }
        .embed(&path)?;
        let provider = Build::inspect(&path)?.key("publish");
        store.add(&path, true, None)?;
        let snapshot = store.change(&[
            Change::Permit(shell.clone()),
            Change::Activate(shell),
            Change::Permit(provider.clone()),
            Change::Activate(provider),
        ])?;
        with_display_catalogue(Some(Arc::new(snapshot)), || {
            for source in [
                "[1] | map { publish }",
                "[1] | for-each 'publish text --priority={}'",
            ] {
                let mut expression: CloudTerrastodonShellExpression = source.parse()?;
                assert!(!expression.is_read_only()?, "{source}");
                let error = expression.review_read_only().unwrap_err();
                assert!(
                    format!("{error:#}").contains("publish is unavailable in read-only mode"),
                    "{error:#}"
                );
            }
            Ok(())
        })
    }
}
