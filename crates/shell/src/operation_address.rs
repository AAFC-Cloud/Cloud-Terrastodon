use crate::AgentShellStage;
use crate::CloudTerrastodonShellExpression;
use crate::TablePresentation;
use crate::shell_token::ShellToken;
use crate::shell_token_stream::ShellTokenStream;
use cloud_terrastodon_ctmp::Command;
use cloud_terrastodon_mods::Snapshot;
use eyre::Result;
use eyre::ensure;
use facet::Facet;
use std::fmt::Display;
use std::str::FromStr;

/// UI expressions have one read operation and a terminal presentation stage.
/// Navigating to an address never runs the source.
#[derive(Clone, Debug, Eq, PartialEq, Facet)]
pub struct OperationAddress {
    pub source: Vec<String>,
    pub table: TablePresentation,
}

impl OperationAddress {
    pub fn operation(&self) -> String {
        self.source
            .iter()
            .map(|s| ShellTokenStream::quote_argument(s))
            .collect::<Vec<_>>()
            .join(" ")
    }

    pub fn resolve(&self) -> Result<(CloudTerrastodonShellExpression, AgentShellStage)> {
        let expression = self
            .operation()
            .parse::<CloudTerrastodonShellExpression>()?;
        let stage = expression.single_stage()?.clone();
        ensure!(
            stage.global_args.is_empty() && stage.is_read_only()?,
            "a page requires one read-only operation"
        );
        ensure!(
            stage.built_in()?.is_none() || stage.command == "azure resource-group list",
            "unsupported operation page {}",
            stage.command
        );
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
        let mut source = vec![];
        let mut table_args = vec![];
        let mut presentation = false;
        for token in ShellTokenStream::new(text) {
            match token? {
                ShellToken::Pipe if !presentation => presentation = true,
                ShellToken::Literal(arg) if presentation => table_args.push(arg),
                ShellToken::Literal(arg) => source.push(arg),
                _ => {
                    eyre::bail!("expected one operation followed by a table");
                }
            }
        }
        if source.first().is_some_and(|arg| arg == "ct") {
            source.remove(0);
        }
        ensure!(
            !source.is_empty() && table_args.first().is_some_and(|s| s == "table"),
            "expected a source and | table"
        );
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
        Ok(Self { source, table })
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
