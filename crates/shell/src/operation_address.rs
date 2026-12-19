use crate::AgentShellStage;
use crate::CloudTerrastodonShellContext;
use crate::CloudTerrastodonShellExpression;
use crate::ShellContextKind;
use crate::TablePresentation;
use crate::shell_token::ShellToken;
use crate::shell_token_stream::ShellTokenStream;
use cloud_terrastodon_ctmp::Command;
use cloud_terrastodon_mods::Snapshot;
use eyre::Result;
use eyre::WrapErr;
use eyre::ensure;
use facet::Facet;
use std::fmt::Display;
use std::str::FromStr;

/// UI expressions have a read-only pipeline and a terminal presentation stage.
/// Navigating to an address never runs the source.
#[derive(Clone, Debug, Eq, PartialEq, Facet)]
#[cfg_attr(debug_assertions, facet(deny_unknown_fields))]
pub struct OperationAddress {
    /// Structured expressions preserve quoting and block boundaries. Legacy addresses store argv.
    #[facet(default,skip_serializing_if=Option::is_none)]
    pub pipeline: Option<String>,
    pub source: Vec<String>,
    pub table: TablePresentation,
}

impl OperationAddress {
    pub fn operation(&self) -> String {
        if let Some(raw) = &self.pipeline {
            return raw.clone();
        }
        self.source
            .iter()
            .map(|s| ShellTokenStream::quote_argument(s))
            .collect::<Vec<_>>()
            .join(" ")
    }

    pub fn resolve(&self) -> Result<(CloudTerrastodonShellExpression, AgentShellStage)> {
        let mut expression = self
            .operation()
            .parse::<CloudTerrastodonShellExpression>()?;
        let stages = expression.review_stages(None).wrap_err(
            "Expected a read-only page. Use an ActionCell or Notebook for effectful commands",
        )?;
        // Foreign transforms need the same active provider check as sources.
        let mut snapshot = None;
        // Page execution has a workspace but cannot satisfy a terminal prompt.
        let page_context = CloudTerrastodonShellContext::new([ShellContextKind::ShellWorkspace]);
        for stage in &stages {
            let command = stage.built_in()?;
            if command.is_none() {
                let active = match &snapshot {
                    Some(active) => active,
                    None => snapshot.insert(crate::mod_store()?.snapshot()?),
                };
                stage.require_active(active)?;
            }
            // Built-in commands declare page eligibility explicitly so finite
            // row-streaming inventory queries remain usable as pages while
            // interactive runs and unbounded watches opt out. Foreign CTMP
            // providers use their resolved stream and effect contract.
            let page_eligible = match command {
                Some(command) => command.registration.page_eligible,
                None => !stage.streams_rows,
            };
            ensure!(
                page_eligible && stage.is_read_only()?,
                "{} cannot run in a page. Use an ActionCell or Notebook",
                stage.command
            );
            stage.require_context(&page_context)?;
        }
        let stage = stages
            .into_iter()
            .next()
            .ok_or_else(|| eyre::eyre!("missing page source"))?;
        ensure!(
            !stage.needs_pipeline_input,
            "a page requires a complete source"
        );
        Ok((expression, stage))
    }

    pub fn destinations(snapshot: &Snapshot) -> Vec<(String, String, String, Self)> {
        fn visit(
            command: &Command,
            path: &mut Vec<String>,
            owner: &str,
            out: &mut Vec<(String, String, String, OperationAddress)>,
        ) {
            path.push(command.name.clone());
            if let Some(nav) = &command.navigation {
                let mut source = path.clone();
                source.extend(nav.arguments.clone());
                out.push((
                    format!("{owner}/{}", nav.id),
                    nav.icon.clone(),
                    nav.label.clone(),
                    OperationAddress {
                        pipeline: None,
                        source,
                        table: Default::default(),
                    },
                ));
            }
            for child in &command.children {
                visit(child, path, owner, out);
            }
            path.pop();
        }
        let mut out = vec![];
        for (build, descriptor) in snapshot.foreign() {
            for root in &descriptor.commands {
                visit(root, &mut vec![], &build.key(&descriptor.id), &mut out);
            }
        }
        out
    }

    pub fn option(&self, name: &str) -> Option<&str> {
        self.source
            .windows(2)
            .find(|pair| pair[0] == name)
            .map(|pair| pair[1].as_str())
    }

    pub fn set_option(&mut self, name: &str, value: &str) {
        if let Some(i) = self.source.iter().position(|s| s == name) {
            self.source.drain(i..(i + 2).min(self.source.len()));
        }
        if !value.is_empty() {
            self.source.extend([name.into(), value.into()]);
        }
    }
}

impl FromStr for OperationAddress {
    type Err = eyre::Report;
    fn from_str(text: &str) -> Result<Self> {
        Self::parse_with_owner(text).map(|(address, _)| address)
    }
}

impl OperationAddress {
    /// Parse and validate a page once, retaining the source operation for tab ownership.
    pub fn parse_with_owner(text: &str) -> Result<(Self, String)> {
        let text = text.trim();
        let text = text.strip_prefix("ct ").unwrap_or(text).trim();
        ensure!(
            ShellTokenStream::split_top_level(text, &[';'])?.len() == 1,
            "A page accepts one pipeline. Use Notebook cells for multiple statements"
        );
        let mut stages = ShellTokenStream::split_top_level(text, &['|'])?;
        let mut table_args = vec!["table".to_owned()];
        if stages.len() > 1
            && stages.last().and_then(|s| s.split_whitespace().next()) == Some("table")
        {
            table_args = ShellTokenStream::new(stages.pop().unwrap_or_default())
                .map(|t| match t? {
                    ShellToken::Literal(a) => Ok(a),
                    _ => {
                        eyre::bail!("expected table arguments");
                    }
                })
                .collect::<Result<Vec<_>>>()?;
        }
        let raw = stages.join("|").trim().to_owned();
        ensure!(!raw.is_empty(), "missing source");
        let mut source = vec![];
        let mut pipeline = None;
        for t in ShellTokenStream::new(&raw) {
            match t? {
                ShellToken::Literal(a) => source.push(a),
                _ => {
                    pipeline = Some(raw.clone());
                    source.clear();
                    break;
                }
            }
        }
        let table = figue::from_slice::<TablePresentation>(
            &table_args[1..]
                .iter()
                .map(String::as_str)
                .collect::<Vec<_>>(),
        )
        .into_result()
        .map_err(|e| eyre::eyre!("invalid table arguments: {e}"))?
        .get();
        ensure!(
            table.filter.is_empty() || table.filter.contains('='),
            "use --filter field=value"
        );
        let address = Self {
            source,
            table,
            pipeline,
        };
        let (_, source) = address.resolve().wrap_err(
            "Use a read-only pipeline here. Use an ActionCell or Notebook for writes and streams",
        )?;
        Ok((address, source.operation_name))
    }
}

impl Display for OperationAddress {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "ct {} | table", self.operation())?;
        let table = &self.table;
        for (name, value) in [
            ("search", &table.search),
            ("filter", &table.filter),
            ("group", &table.group),
            ("sort", &table.sort),
            ("reveal", &table.reveal),
        ] {
            if !value.is_empty() {
                write!(f, " --{name} {}", ShellTokenStream::quote_argument(value))?;
            }
        }
        if table.descending {
            write!(f, " --descending")?;
        }
        Ok(())
    }
}

cloud_terrastodon_registry::register_thing!(OperationAddress);
#[test]
fn page_pipeline() -> Result<()> {
    let a = "ct echo hello | count".parse::<OperationAddress>()?;
    assert_eq!(a, a.to_string().parse()?);
    let error = "agent prompt set hello"
        .parse::<OperationAddress>()
        .unwrap_err();
    assert!(format!("{error:#}").contains("agent prompt set cannot run in a page"));
    Ok(())
}

#[test]
fn pages_allow_finite_inventory_streams_and_reject_watches_and_terminal_commands() -> Result<()> {
    // Finite row-streaming inventory queries stay eligible as Omnibar pages.
    "ct az rg list | count"
        .parse::<OperationAddress>()?
        .resolve()?;
    for (pipeline, diagnostic) in [
        ("job watch example", "job watch cannot run in a page"),
        ("mod event watch", "mod event watch cannot run in a page"),
        ("agent window list", "requires interactive-terminal"),
    ] {
        // Each pipeline resolves and passes ordinary read-only admission.
        pipeline
            .parse::<CloudTerrastodonShellExpression>()?
            .review_read_only()?;
        let address = OperationAddress {
            pipeline: Some(pipeline.into()),
            source: Vec::new(),
            table: TablePresentation::default(),
        };
        let Err(error) = address.resolve() else {
            panic!("accepted {pipeline} as a page");
        };
        assert!(
            format!("{error:#}").contains(diagnostic),
            "{pipeline}: {error:#}"
        );
    }
    Ok(())
}
