use cloud_terrastodon_execution::FieldProvenancePath;
use cloud_terrastodon_execution::ProvenanceSource;
use cloud_terrastodon_execution::ValueProvenance;
use figue::DriverOutput;
use figue::Provenance;
use std::collections::BTreeMap;
/// Preserve source identity without carrying raw argument values or file contents.
pub fn figue_provenance_source(source: &Provenance) -> ProvenanceSource {
    match source {
        Provenance::Cli { arg, .. } => ProvenanceSource::CliArg { arg: arg.clone() },
        Provenance::Env { var, .. } => ProvenanceSource::EnvVar { var: var.clone() },
        Provenance::File { file, key_path, .. } => ProvenanceSource::ConfigFile {
            path: file.path.to_string(),
            key_path: key_path.clone(),
        },
        Provenance::Default => ProvenanceSource::Default,
    }
}
pub fn figue_field_provenance<T>(
    output: &DriverOutput<T>,
) -> eyre::Result<BTreeMap<FieldProvenancePath, ValueProvenance>> {
    output
        .field_provenance()
        .into_iter()
        .map(|(path, source)| {
            eyre::Ok((
                FieldProvenancePath::new(path)?,
                ValueProvenance::new().with_source(figue_provenance_source(&source)),
            ))
        })
        .collect()
}
#[test]
fn bridge_drops_payloads() {
    use figue::ConfigFile;
    use std::sync::Arc;
    for (source, expected) in [
        (
            Provenance::Cli {
                arg: "--x".into(),
                value: "private".into(),
            },
            ProvenanceSource::CliArg { arg: "--x".into() },
        ),
        (
            Provenance::Env {
                var: "X".into(),
                value: "private".into(),
            },
            ProvenanceSource::EnvVar { var: "X".into() },
        ),
        (
            Provenance::File {
                file: Arc::new(ConfigFile::new("config", "private")),
                key_path: "a.b".into(),
                offset: 0,
                len: 7,
            },
            ProvenanceSource::ConfigFile {
                path: "config".into(),
                key_path: "a.b".into(),
            },
        ),
        (Provenance::Default, ProvenanceSource::Default),
    ] {
        assert_eq!(figue_provenance_source(&source), expected);
    }
}
