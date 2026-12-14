use crate::{AudioEvent, StreamLink, acceptor_on, audio_service::AudioService};
use cloud_terrastodon_ctmp::{Manifest, ModDescriptor, Output, PROTOCOL, StdioCall, TypeGraph};
use eyre::{Result, ensure, eyre};
use facet::Facet;
use teamy_cancellation::CancellationToken;
use tokio::sync::mpsc::UnboundedSender;
use vox::{Rx, Tx};

#[vox::service]
pub trait Audio {
    async fn describe(&self) -> String;
    async fn invoke(&self, request: String, events: Tx<AudioEvent>, cancel: Rx<bool>) -> bool;
}

pub fn dispatch<T: Facet<'static>>(
    provider: &str,
    version: &str,
    alias: &str,
    path: &[&str],
    many: bool,
    configure: impl FnOnce(&mut cloud_terrastodon_ctmp::Command),
    run: fn(&[String], CancellationToken, UnboundedSender<AudioEvent>) -> Result<()>,
) -> Result<()> {
    let mut descriptor = ModDescriptor::from_cli::<T>(provider, &[alias])?;
    let mut types = TypeGraph::new(provider);
    let result = types.export(<Result<String, String>>::SHAPE)?;
    for (id, thing) in types.finish() {
        if let Some(existing) = descriptor.things.get(&id) {
            ensure!(existing == &thing, "inconsistent type {id}");
        }
        descriptor.things.insert(id, thing);
    }
    let mut leaf = &mut descriptor.commands[0];
    for name in path {
        leaf = leaf
            .children
            .iter_mut()
            .find(|child| &child.name == name)
            .ok_or_else(|| eyre!("unregistered path {name}"))?;
    }
    let contract = leaf
        .contract
        .as_mut()
        .ok_or_else(|| eyre!("missing operation"))?;
    ensure!(!contract.effects.is_empty(), "missing operation effects");
    contract.output = if many {
        Output::Stream(result)
    } else {
        Output::Value(result)
    };
    leaf.transport = Some(StdioCall::TRANSPORT.into());
    configure(leaf);
    let spec = leaf.arguments.clone();
    let mut linked = Manifest {
        protocol: PROTOCOL,
        provider: provider.into(),
        version: version.into(),
        mods: vec![descriptor],
        dependencies: Default::default(),
    };
    if std::env::args_os().nth(1).as_deref() == Some(std::ffi::OsStr::new("--ctmp-export")) {
        print!("{}", linked.encode()?);
        return Ok(());
    }
    linked.dependencies =
        Manifest::inspect(&std::fs::read(std::env::current_exe()?)?)?.dependencies;
    let service = AudioService {
        registration: linked.encode()?,
        command: format!("{provider} {}", path.join(" ")),
        spec,
        run,
    };
    tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()?
        .block_on(async move {
            let connection =
                acceptor_on(StreamLink::stdio().max_receive_frame_bytes(9 * 1024 * 1024))
                    .on_lane(AudioDispatcher::new(service))
                    .establish_connection()
                    .await
                    .map_err(|e| eyre!("Vox accept: {e:?}"))?;
            connection.closed().await;
            Ok(())
        })
}
