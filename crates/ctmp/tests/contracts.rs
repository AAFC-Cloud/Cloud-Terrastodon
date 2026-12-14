use cloud_terrastodon_ctmp::Manifest;
use cloud_terrastodon_ctmp::ModDescriptor;
use cloud_terrastodon_ctmp::PROTOCOL;
use cloud_terrastodon_ctmp::Thing;
use cloud_terrastodon_ctmp::TypeGraph;
use eyre::Result;
use facet::Facet;
use std::collections::BTreeMap;

mod original {
    use facet::Facet;
    #[derive(Facet)]
    #[facet(transparent)]
    pub struct ClipId(pub String);
}

mod moved {
    use facet::Facet;
    #[derive(Facet)]
    #[facet(transparent)]
    pub struct ClipId(pub String);
}

#[derive(Facet)]
struct Clip {
    #[facet(rename = "id")]
    identifier: original::ClipId,
    #[facet(sensitive)]
    key: String,
    #[facet(skip)]
    transient: bool,
}

fn fixture() -> Result<Manifest> {
    let mut producer = TypeGraph::new("audio");
    let mut consumer = TypeGraph::new("player");
    consumer.bind::<moved::ClipId>("audio", "ClipId")?;
    producer.export(Vec::<Option<Clip>>::SHAPE)?;
    consumer.export(moved::ClipId::SHAPE)?;
    Ok(Manifest {
        protocol: PROTOCOL,
        provider: "studio".into(),
        version: "1".into(),
        mods: vec![
            ModDescriptor {
                id: "audio".into(),
                commands: vec![],
                things: producer.finish(),
            },
            ModDescriptor {
                id: "player".into(),
                commands: vec![],
                things: consumer.finish(),
            },
        ],
        dependencies: BTreeMap::new(),
    })
}

#[test]
fn nested_fields_and_shared_ids_are_stable_across_source_moves() -> Result<()> {
    let mut manifest = fixture()?;
    let types = &manifest.mods[0].things;
    assert_eq!(
        types["audio::Clip"],
        Thing::Record(BTreeMap::from([("id".into(), "audio::ClipId".into())]))
    );
    assert!(types.contains_key("audio::ClipId"));
    let bytes = manifest.encode()?;
    assert_eq!(Manifest::decode(bytes.as_bytes())?, manifest);
    manifest.mods.reverse();
    manifest.validate()?;
    manifest.mods[0]
        .things
        .insert("audio::ClipId".into(), Thing::Scalar("bool".into()));
    assert!(manifest.validate().is_err());
    Ok(())
}

#[test]
fn ambiguous_types_and_dangling_edges_are_rejected() -> Result<()> {
    let mut types = TypeGraph::new("audio");
    types.export(original::ClipId::SHAPE)?;
    assert!(types.export(moved::ClipId::SHAPE).is_err());
    let mut manifest = fixture()?;
    manifest.mods[0].things.remove("audio::ClipId");
    assert!(manifest.validate().is_err());
    Ok(())
}

#[cfg(windows)]
#[test]
fn reads_a_copy_of_the_test_executable_as_bytes() -> Result<()> {
    let directory = tempfile::tempdir()?;
    let staged = directory.path().join("unsigned.exe");
    std::fs::copy(std::env::current_exe()?, &staged)?;
    let manifest = fixture()?;
    assert!(Manifest::inspect(&std::fs::read(&staged)?).is_err());
    manifest.embed(&staged)?;
    let image = std::fs::read(staged)?;
    assert_eq!(Manifest::inspect(&image)?, manifest);
    assert!(Manifest::inspect(&image[..256]).is_err());
    let mut corrupt = image;
    let encoded = manifest.encode()?;
    let offset = corrupt
        .windows(encoded.len())
        .position(|w| w == encoded.as_bytes())
        .unwrap();
    corrupt[offset] = b'!';
    assert!(Manifest::inspect(&corrupt).is_err());
    Ok(())
}

#[test]
fn single_call_preserves_unit_text_and_provider_errors() -> Result<()> {
    for response in [
        Ok(None),
        Ok(Some(String::new())),
        Ok(Some("hello\nworld".to_owned())),
        Err("provider failed".to_owned()),
    ] {
        let frame = facet_json::to_string(&response)?;
        let parsed: Result<Option<String>, String> = facet_json::from_str(&frame)?;
        assert_eq!(parsed, response);
    }
    Ok(())
}
