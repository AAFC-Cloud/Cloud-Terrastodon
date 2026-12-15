//! Independent offline provider used to check discovery and launch isolation.
use cloud_terrastodon_ctmp::Manifest;
use cloud_terrastodon_registry::ActionSubspaceSpec;
use cloud_terrastodon_registry::Effect;
use cloud_terrastodon_registry::ExecutionFuture;
use cloud_terrastodon_registry::ProviderOperation;
use cloud_terrastodon_registry::SingleActionSubspace;
use cloud_terrastodon_registry::register_operation;
use cloud_terrastodon_registry::register_thing;
use facet::Facet;
use teamy_cancellation::CancellationScope;

#[derive(Facet)]
struct Cli {
    #[facet(figue::subcommand)]
    command: Command,
}

#[derive(Facet)]
#[repr(u8)]
enum Command {
    /// Show recent rainfall.
    Recent(Recent),
    /// Clear previous readings in the standalone app.
    Reset(Reset),
}

#[derive(Facet)]
struct Reset;

#[derive(Facet)]
struct Recent;

#[derive(Facet)]
struct Station {
    code: String,
}

#[derive(Facet)]
struct Reading {
    station: Station,
    #[facet(rename = "millimetres")]
    amount: u32,
    #[facet(sensitive)]
    secret: String,
    #[facet(skip)]
    local: bool,
}

register_thing!(Recent);
register_operation!(Recent, provider);

impl ProviderOperation for Recent {
    type Service = ();
    type Output = Vec<Reading>;
    type Error = eyre::Report;
    type Subspace = SingleActionSubspace;

    fn subspace(&self) -> Self::Subspace {
        SingleActionSubspace::Default
    }

    fn subspace_spec(_: Self::Subspace) -> ActionSubspaceSpec {
        ActionSubspaceSpec::leaf(&[Effect::Read])
    }

    fn invoke<'a>(self, _: &'a (), _: &'a CancellationScope) -> ExecutionFuture<'a, Self::Output> {
        Box::pin(async {
            Ok(vec![Reading {
                station: Station {
                    code: "TEST".into(),
                },
                amount: 42,
                secret: String::new(),
                local: true,
            }])
        })
    }
}

fn main() -> eyre::Result<()> {
    if let Some(marker) = std::env::var_os("CTMP_TEST_LAUNCH_MARKER") {
        std::fs::File::create_new(marker)?;
    }
    if std::env::args().nth(1).as_deref() == Some("--ctmp-export") {
        let mut descriptor =
            cloud_terrastodon_ctmp::ModDescriptor::from_cli::<Cli>("rain-gauge", &["rain"])?;
        let recent = descriptor.commands[0]
            .children
            .iter_mut()
            .find(|c| c.name == "recent")
            .ok_or_else(|| eyre::eyre!("rain-gauge has no recent command"))?;
        recent.navigation = Some(cloud_terrastodon_ctmp::Navigation {
            id: "readings".into(),
            label: "Recent rainfall".into(),
            icon: "☂".into(),
            arguments: vec![],
        });
        let manifest = Manifest {
            protocol: cloud_terrastodon_ctmp::PROTOCOL,
            provider: "rain-gauge".into(),
            version: "1".into(),
            mods: vec![descriptor],
            dependencies: Default::default(),
        };
        println!("{}", manifest.encode()?);
        return Ok(());
    }
    Ok(())
}
