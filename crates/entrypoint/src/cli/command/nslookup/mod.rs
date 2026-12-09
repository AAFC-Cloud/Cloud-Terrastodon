use cloud_terrastodon_command::CancellationScope;
use cloud_terrastodon_execution::CloudTerrastodonExecutor;
use cloud_terrastodon_execution::ExecutionFuture;
use cloud_terrastodon_execution::Operation;
use cloud_terrastodon_execution::Peek;
use cloud_terrastodon_registry::ActionSubspaceSpec;
use cloud_terrastodon_registry::Effect;
use cloud_terrastodon_registry::SingleActionSubspace;
use eyre::Context;
use eyre::Result;
use eyre::bail;
use facet::Facet;
use facet::Shape;
use hickory_resolver::TokioResolver;
use hickory_resolver::config::ResolverConfig;
use hickory_resolver::config::ResolverOpts;
use hickory_resolver::proto::rr::RData;
use hickory_resolver::proto::rr::RecordType;
use hickory_resolver::system_conf::read_system_conf;
use std::collections::BTreeSet;
use std::collections::HashSet;
use std::io::Write;
use std::net::IpAddr;

/// Resolve a host name to IP addresses.
#[derive(Facet, Debug, Clone)]
pub struct NslookupArgs {
    /// Host name or IP address to resolve.
    #[facet(figue::positional)]
    pub target: String,
}

#[derive(Debug, Clone, Facet)]
pub struct NslookupOutput {
    pub server: Option<String>,
    pub name: Option<String>,
    pub addresses: Vec<IpAddr>,
    pub aliases: Vec<String>,
}

impl NslookupArgs {
    pub async fn invoke(self, cancellation: &CancellationScope) -> Result<()> {
        let output = resolve_nslookup(&self.target).await?;
        let stdout = std::io::stdout();
        write_nslookup_output(&output, &mut stdout.lock(), cancellation)?;
        Ok(())
    }
}

impl Operation for NslookupArgs {
    type Subspace = SingleActionSubspace;
    type Output = NslookupOutput;
    type Error = eyre::Report;

    const OPERATION_SHAPE: &'static Shape = Self::SHAPE;

    fn inspect_arguments<F, R>(&self, inspect: F) -> R
    where
        F: FnOnce(Peek<'_, '_>) -> R,
    {
        inspect(Peek::new(self))
    }

    fn subspace(&self) -> Self::Subspace {
        SingleActionSubspace::Default
    }

    fn subspace_spec(_subspace: Self::Subspace) -> ActionSubspaceSpec {
        ActionSubspaceSpec::leaf(&[Effect::Read])
    }

    fn invoke<'a>(self, _executor: CloudTerrastodonExecutor) -> ExecutionFuture<'a, Self::Output>
    where
        Self: 'a,
    {
        Box::pin(async move { resolve_nslookup(&self.target).await })
    }
}

cloud_terrastodon_registry::register_thing!(NslookupArgs);

cloud_terrastodon_registry::register_operation!(
    NslookupArgs,
    cli {
        ask_by_default: true,
    },
);

cloud_terrastodon_app::register_cli_text_formatter!(
    NslookupArgs,
    NslookupOutput,
    write_nslookup_output
);

async fn resolve_nslookup(target: &str) -> Result<NslookupOutput> {
    let target = target.trim();
    if target.is_empty() {
        bail!("target cannot be empty");
    }

    let (resolver, resolver_server) = build_system_resolver().await?;

    if let Ok(ip) = target.parse::<IpAddr>() {
        let name = resolver
            .reverse_lookup(ip)
            .await
            .ok()
            .and_then(|reverse| {
                reverse.answers().iter().find_map(|record| match &record.data {
                    RData::PTR(name) => Some(trim_fqdn_dot(name.to_utf8())),
                    _ => None,
                })
            });
        return Ok(NslookupOutput {
            server: resolver_server,
            name,
            addresses: vec![ip],
            aliases: Vec::new(),
        });
    }

    let (canonical_name, aliases) = resolve_cname_chain(&resolver, target).await?;

    let lookup = resolver
        .lookup_ip(canonical_name.clone())
        .await
        .with_context(|| format!("failed to resolve '{target}'"))?;

    let unique_ips = lookup
        .iter()
        .collect::<BTreeSet<_>>()
        .into_iter()
        .collect::<Vec<_>>();
    if unique_ips.is_empty() {
        bail!("no addresses were found for '{target}'");
    }

    Ok(NslookupOutput {
        server: resolver_server,
        name: Some(canonical_name),
        addresses: unique_ips,
        aliases,
    })
}

fn write_nslookup_output(
    output: &NslookupOutput,
    writer: &mut dyn Write,
    cancellation: &CancellationScope,
) -> Result<()> {
    if let Some(server) = &output.server {
        writeln!(writer, "Server:\t{server}")?;
        writeln!(writer)?;
    }

    if let Some(name) = &output.name {
        writeln!(writer, "Name:\t{name}")?;
    }
    for ip in &output.addresses {
        cancellation.bail_if_cancelled()?;
        writeln!(writer, "Address:\t{ip}")?;
    }
    if !output.aliases.is_empty() {
        let mut aliases_iter = output.aliases.iter();
        if let Some(first) = aliases_iter.next() {
            writeln!(writer, "Aliases:\t{first}")?;
        }
        for alias in aliases_iter {
            writeln!(writer, "\t\t{alias}")?;
        }
    }

    Ok(())
}

async fn build_system_resolver() -> Result<(TokioResolver, Option<String>)> {
    let (config, opts): (ResolverConfig, ResolverOpts) =
        read_system_conf().context("reading system DNS configuration")?;

    let server_ip = config.name_servers().first().map(|ns| ns.ip);

    let resolver = TokioResolver::builder_with_config(config, Default::default())
        .with_options(opts)
        .build()?;

    let server_display = if let Some(ip) = server_ip {
        let hostname = resolver.reverse_lookup(ip).await.ok().and_then(|lookup| {
            lookup
                .answers()
                .iter()
                .find_map(|record| match &record.data {
                    RData::PTR(name) => Some(trim_fqdn_dot(name.to_utf8())),
                    _ => None,
                })
        });
        Some(match hostname {
            Some(hostname) => format!("{hostname}\nAddress:\t{ip}"),
            None => format!("{ip}"),
        })
    } else {
        None
    };

    Ok((resolver, server_display))
}

async fn resolve_cname_chain(
    resolver: &TokioResolver,
    query: &str,
) -> Result<(String, Vec<String>)> {
    let mut current = query.to_string();
    let mut aliases = vec![current.clone()];
    let mut seen = HashSet::from([current.clone()]);

    loop {
        let lookup = resolver.lookup(current.clone(), RecordType::CNAME).await;
        let Ok(lookup) = lookup else {
            break;
        };

        let next = lookup
            .answers()
            .iter()
            .find_map(|record| match &record.data {
                RData::CNAME(name) => Some(trim_fqdn_dot(name.to_utf8())),
                _ => None,
            });
        let Some(next) = next else {
            break;
        };

        if !seen.insert(next.clone()) {
            break;
        }

        current = next.clone();
        aliases.push(next);
    }

    let canonical = current;
    aliases.retain(|x| x != &canonical);
    Ok((canonical, aliases))
}

fn trim_fqdn_dot(name: String) -> String {
    name.trim_end_matches('.').to_string()
}
