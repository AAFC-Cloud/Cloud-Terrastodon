//! Standalone local transport fixture. The harness uses an isolated directory
//! to observe launches, inject a bad handshake and delay a single request.
use cloud_terrastodon_ctmp::{Manifest, ModDescriptor, Navigation, PROTOCOL};
use cloud_terrastodon_ctmp_vox::{Provider, ProviderDispatcher, Status, StreamLink, acceptor_on};
use cloud_terrastodon_registry::{
    ActionSubspaceSpec, Effect, ExecutionFuture, ProviderOperation, SingleActionSubspace,
    register_operation, register_thing,
};
use facet::Facet;
use std::sync::atomic::{AtomicU32, Ordering};
use teamy_cancellation::{CancellationScope, CancellationToken};

#[derive(Facet)]
struct Cli {
    #[facet(figue::subcommand)]
    command: Command,
}

#[derive(Facet)]
#[repr(u8)]
enum Command {
    /// Report readiness and the lifetime count for this process.
    Status(StatusQuery),
}

#[derive(Facet)]
struct StatusQuery {
    /// Optional diagnostic label.
    #[facet(figue::positional)]
    label: Option<String>,
}

register_thing!(StatusQuery);
register_operation!(StatusQuery, provider);

impl ProviderOperation for StatusQuery {
    type Service = AtomicU32;
    type Output = Status;
    type Error = eyre::Report;
    type Subspace = SingleActionSubspace;
    fn subspace(&self) -> Self::Subspace {
        SingleActionSubspace::Default
    }
    fn subspace_spec(_: Self::Subspace) -> ActionSubspaceSpec {
        ActionSubspaceSpec::leaf(&[Effect::Read])
    }
    fn invoke<'a>(
        self,
        calls: &'a AtomicU32,
        _: &'a CancellationScope,
    ) -> ExecutionFuture<'a, Status> {
        Box::pin(async move {
            if self.label.as_deref() == Some("slow") {
                tokio::time::sleep(std::time::Duration::from_secs(60)).await;
            }
            Ok(Status {
                ready: true,
                pid: std::process::id(),
                calls: calls.fetch_add(1, Ordering::Relaxed) + 1,
            })
        })
    }
}

fn registration() -> eyre::Result<Manifest> {
    let mut descriptor = ModDescriptor::from_cli::<Cli>("probe", &[])?;
    descriptor.commands[0].children[0].navigation = Some(Navigation {
        id: "health".into(),
        label: "Provider status".into(),
        icon: "✓".into(),
        arguments: vec![],
    });
    Ok(Manifest {
        protocol: PROTOCOL,
        provider: "probe".into(),
        version: "1".into(),
        mods: vec![descriptor],
        dependencies: Default::default(),
    })
}

#[derive(Clone)]
struct Service {
    registration: String,
    instrument: bool,
}

impl Provider for Service {
    async fn describe(&self) -> String {
        if self.instrument && std::path::Path::new("mismatch").exists() {
            let Ok(mut manifest) = registration() else {
                return String::new();
            };
            manifest.version = "other".into();
            manifest.encode().unwrap_or_default()
        } else {
            self.registration.clone()
        }
    }
    async fn status(&self, command: String, arguments: String) -> Status {
        let unavailable = Status {
            ready: false,
            pid: std::process::id(),
            calls: 0,
        };
        let Ok(args) =
            facet_json::from_str::<std::collections::BTreeMap<String, Vec<String>>>(&arguments)
        else {
            return unavailable;
        };
        if command != "probe status" || args.keys().any(|key| key != "label") {
            return unavailable;
        }
        let mut argv = vec!["status"];
        if let Some(values) = args.get("label") {
            argv.push("--");
            argv.extend(values.iter().map(String::as_str));
        }
        let Ok(parsed) = figue::from_slice::<Cli>(&argv).into_result() else {
            return unavailable;
        };
        let Command::Status(query) = parsed.get().command;
        if self.instrument
            && std::fs::write("invoked", query.label.as_deref().unwrap_or_default()).is_err()
        {
            return unavailable;
        }
        static CALLS: AtomicU32 = AtomicU32::new(0);
        CancellationToken::new()
            .with_async_scope(async |scope| query.invoke(&CALLS, &scope).await)
            .await
            .unwrap_or(unavailable)
    }
}

#[tokio::main(flavor = "current_thread")]
async fn main() -> eyre::Result<()> {
    let manifest = registration()?.encode()?;
    match std::env::args().nth(1).as_deref() {
        Some("--ctmp-export") => println!("{manifest}"),
        Some("--ctmp-serve") => {
            let instrument = std::path::Path::new("ctmp-test-markers").is_file();
            if instrument {
                std::fs::write("started", std::process::id().to_string())?;
            }
            let connection = acceptor_on(StreamLink::stdio().max_receive_frame_bytes(1024 * 1024))
                .on_lane(ProviderDispatcher::new(Service {
                    registration: manifest,
                    instrument,
                }))
                .establish_connection()
                .await
                .map_err(|e| eyre::eyre!("{e:?}"))?;
            connection.closed().await;
        }
        _ => return Err(eyre::eyre!("expected CTMP request")),
    }
    Ok(())
}
