use super::CanvasAction;
use super::CanvasCardKind;
use super::CanvasDocument;
use super::CanvasExportOptions;
use super::CanvasHistoryAction;
use super::CanvasResourceAddress;
use super::CanvasScene;
use super::CanvasStore;
use super::JsonCanvas;
use crate::interactive_scene_fields::custom_data;
use crate::interactive_scene_fields::number;
use crate::interactive_scene_fields::set;
use crate::interactive_scene_fields::string;
use eyre::Result;
use std::collections::HashMap;
use teamy_cancellation::CancellationToken;

const ADDRESS: &str = "ct excalidraw list";

fn insert() -> Result<CanvasAction> {
    Ok(CanvasAction::Reference {
        at: [40., -8.],
        address: ADDRESS.parse()?,
    })
}

fn change(value: &str) -> Result<CanvasAction> {
    Ok(CanvasAction::SetReference {
        address: value.parse()?,
    })
}

#[test]
fn card_appearance_survives_reopen_without_changing_the_destination() -> Result<()> {
    use super::CanvasCardPresentation;
    let presentation = CanvasCardPresentation {
        title: "Synthetic subscription".into(),
        subtitle: "00000000-0000-0000-0000-000000000001".into(),
        icon: Some("AzureStorageAccountIcon".parse()?),
    };
    let action = CanvasAction::SetCard {
        presentation: presentation.clone(),
    };
    let wire = facet_json::to_string(&action)?;
    let doc = CanvasDocument::open(CanvasScene::blank()?)?
        .apply(&[insert()?, facet_json::from_str(&wire)?])?;
    let reopened = CanvasDocument::open(doc.scene().clone())?;
    let item = &reopened.drawing().elements[0];
    assert_eq!(item.resource_address(), Some(ADDRESS));
    assert_eq!(
        item.reference.card_presentation.as_ref(),
        Some(&presentation)
    );
    let changed = doc.apply(&[change("ct another")?])?;
    assert_eq!(
        changed
            .selected()
            .unwrap()
            .reference
            .card_presentation
            .as_ref(),
        Some(&presentation)
    );
    let reset = changed.apply(&[CanvasAction::SetCard {
        presentation: Default::default(),
    }])?;
    assert!(
        reset
            .selected()
            .unwrap()
            .reference
            .card_presentation
            .is_none()
    );
    assert_eq!(
        reset.selected().unwrap().resource_address(),
        Some("ct another")
    );
    Ok(())
}

#[test]
fn address_actions_require_one_line_and_keep_the_wire_spelling() -> Result<()> {
    assert_eq!(
        CanvasResourceAddress::input("\u{a0}ct  list\u{2009}"),
        "ct  list"
    );
    for raw in ["\nct", "\tct", "ct\u{2028}", "ct\u{2029}", "ct\r"] {
        assert!(!CanvasResourceAddress::valid(CanvasResourceAddress::input(
            raw
        )));
    }
    let numeric = change("123")?;
    let encoded = facet_json::to_string(&numeric)?;
    assert!(encoded.contains(r#""address":"123""#));
    assert_eq!(facet_json::from_str::<CanvasAction>(&encoded)?, numeric);
    let action = change(ADDRESS)?;
    let json = facet_json::to_string(&action)?;
    assert_eq!(facet_json::from_str::<CanvasAction>(&json)?, action);
    for raw in ["null", "false", "123", "{}", "[]"] {
        let command = json.replace(&facet_json::to_string(&ADDRESS)?, raw);
        assert!(
            facet_json::from_str::<CanvasAction>(&command).is_err(),
            "{command}"
        );
    }
    for bad in [
        "",
        " ",
        " ct",
        "ct ",
        "ct\nx",
        "ct\rx",
        "ct\tx",
        "ct\0x",
        "ct\u{2028}x",
        "ct\u{2029}x",
    ] {
        assert!(bad.parse::<CanvasResourceAddress>().is_err());
        let raw = facet_json::to_string(&bad)?;
        for action in [insert()?, change(ADDRESS)?] {
            let command =
                facet_json::to_string(&action)?.replace(&facet_json::to_string(&ADDRESS)?, &raw);
            assert!(
                facet_json::from_str::<CanvasAction>(&command).is_err(),
                "{command}"
            );
        }
    }
    Ok(())
}

#[test]
fn changing_a_card_preserves_opaque_data_and_unchanged_edits_are_free() -> Result<()> {
    let mut scene = CanvasDocument::open(CanvasScene::blank()?)?
        .apply(&[insert()?])?
        .scene()
        .clone();
    let fields = scene.elements[0].make_mut();
    let mut data = custom_data(fields)?.unwrap();
    set(&mut data, "foreign", &u64::MAX)?;
    set(fields, "customData", &data)?;
    let before = number(fields, "version").unwrap();
    let doc = CanvasDocument::open(scene)?.apply(&[CanvasAction::SelectAll])?;
    assert!(doc.same_content(&doc.apply(&[change(ADDRESS)?])?));
    let long = format!("ct excalidraw icons {}", "Aé 🚆 ".repeat(30).trim());
    let changed = doc.apply(&[change(&long)?])?;
    let selected = changed.selected().unwrap();
    let card = selected.card.as_ref().unwrap();
    assert_eq!(card.kind, CanvasCardKind::Resource);
    assert!(card.abbreviated);
    assert_eq!(card.lines[0].text, "CT");
    assert_eq!(card.lines.len(), 3);
    let first = &card.lines[1];
    let last = &card.lines[2];
    assert_eq!(first.size, selected.font_size);
    assert_eq!(
        first.position[1] + last.position[1] + last.size * 1.25,
        selected.bounds.height
    );
    assert_eq!(selected.resource_address(), Some(long.as_str()));
    assert!(selected.can_edit_reference() && !selected.can_edit_text());
    let fields = &changed.scene().elements[0];
    assert_eq!(number(fields, "version"), Some(before + 1.));
    assert_eq!(string(fields, "originalText").as_ref(), Some(&long));
    assert!(string(fields, "text").unwrap().contains('\n'));
    let custom = custom_data(fields)?.unwrap();
    assert_eq!(custom["foreign"].as_str(), u64::MAX.to_string());
    assert_eq!(string(&custom, "ctReference").as_ref(), Some(&long));
    let mut preview = selected.clone();
    preview.bounds.height = 32.;
    preview.bounds.width = 200.;
    preview.layout_preview(selected)?;
    assert!(preview.card.is_none());
    let small = changed.apply(&[CanvasAction::Resize {
        bounds: preview.bounds,
    }])?;
    let item = small.selected().unwrap();
    assert!(item.card.is_none());
    assert_eq!(item.resource_address(), Some(long.as_str()));
    let two = small.apply(&[
        CanvasAction::Duplicate { delta: [0., 100.] },
        change(ADDRESS)?,
    ])?;
    assert_eq!(
        two.drawing().elements[0].resource_address(),
        Some(long.as_str())
    );
    assert_eq!(two.drawing().elements[1].resource_address(), Some(ADDRESS));
    assert!(
        two.apply(&[CanvasAction::SelectAll, change(ADDRESS)?])
            .is_err()
    );
    Ok(())
}

#[test]
fn foreign_text_links_files_and_conflicting_metadata_stay_untouched() -> Result<()> {
    let doc = CanvasDocument::open(CanvasScene::blank()?)?.apply(&[insert()?])?;
    for (key, value) in [
        ("text", "edited elsewhere"),
        ("originalText", "edited elsewhere"),
        ("text", "ct\n\nexcalidraw list"),
    ] {
        let mut scene = doc.scene().clone();
        set(scene.elements[0].make_mut(), key, &value)?;
        let foreign = CanvasDocument::open(scene.clone())?;
        assert!(!foreign.drawing().elements[0].can_edit_reference());
        assert!(
            foreign
                .apply(&[CanvasAction::SelectAll, change("other")?])
                .is_err()
        );
        assert_eq!(foreign.scene(), &scene);
    }
    let sample = r#"{"nodes":[
        {"type":"file","id":"a","x":1,"y":2,"width":300,"height":100,"file":"a.md"},
        {"type":"link","id":"b","x":1,"y":2,"width":300,"height":100,"url":"https://example.invalid"},
        {"type":"text","id":"c","x":1,"y":2,"width":300,"height":100,"text":"ct excalidraw list"}
    ],"edges":[]}"#;
    let imported = CanvasDocument::open(JsonCanvas::import(sample)?)?;
    for node in &imported.drawing().elements {
        assert!(node.resource_address().is_none());
        let select = CanvasAction::Select {
            ids: vec![node.id.clone()],
        };
        assert!(imported.apply(&[select, change("other")?]).is_err());
    }
    Ok(())
}

#[test]
#[allow(
    clippy::disallowed_types,
    reason = "Preserve padded JSON scalar spellings when simulating retained fields from an import."
)]
fn retained_boolean_padding_keeps_locks_and_fixed_widths() -> Result<()> {
    use facet_json::RawJson;

    let mut scene = CanvasDocument::open(CanvasScene::blank()?)?
        .apply(&[insert()?])?
        .scene()
        .clone();
    let fields = scene.elements[0].make_mut();
    fields.insert("locked".into(), RawJson::new(" \ntrue \t"));
    fields.insert("autoResize".into(), RawJson::new("\r false \n"));
    let locked = CanvasDocument::open(scene.clone())?;
    assert!(locked.drawing().elements[0].locked);
    assert!(
        locked
            .apply(&[CanvasAction::SelectAll, change("ct")?])
            .is_err()
    );
    set(scene.elements[0].make_mut(), "locked", &false)?;
    let doc = CanvasDocument::open(scene)?;
    let next = doc.apply(&[CanvasAction::SelectAll, change("ct")?])?;
    assert_eq!(
        next.selected().unwrap().bounds,
        doc.drawing().elements[0].bounds
    );
    assert_eq!(
        next.scene().elements[0]["autoResize"].as_str(),
        "\r false \n"
    );
    Ok(())
}

#[test]
fn inspection_distinguishes_verified_addresses_from_opaque_reference_text() -> Result<()> {
    use super::CanvasDrawing;

    let json = r#"{"nodes":[
        {"type":"file","id":"a","x":1,"y":2,"width":300,"height":100,"file":"a.md"},
        {"type":"text","id":"c","x":1,"y":2,"width":300,"height":100,"text":"Plain"}
    ],"edges":[]}"#;
    let doc = CanvasDocument::open(JsonCanvas::import(json)?)?.apply(&[insert()?])?;
    let wire = facet_json::to_string(doc.drawing())?;
    assert!(
        wire.contains(r#""reference":"ct excalidraw list""#),
        "{wire}"
    );
    assert!(wire.contains(r#""reference":"a.md""#), "{wire}");
    let received: CanvasDrawing = facet_json::from_str(&wire)?;
    assert_eq!(received.elements[0].reference.as_deref(), Some("a.md"));
    assert!(received.elements[0].resource_address().is_none());
    assert!(received.elements[1].reference.as_deref().is_none());
    assert!(received.elements[2].can_edit_reference());
    let invalid = wire.replace(r#""reference":"ct excalidraw list""#, r#""reference":null"#);
    assert_ne!(wire, invalid);
    assert!(facet_json::from_str::<CanvasDrawing>(&invalid).is_err());
    Ok(())
}

#[test]
fn marked_json_text_preserves_the_whole_address_through_edits() -> Result<()> {
    let long = format!("ct excalidraw icons {}", "labels".repeat(42));
    let native =
        CanvasDocument::open(CanvasScene::blank()?)?.apply(&[insert()?, change(&long)?])?;
    assert!(JsonCanvas::export(&native, &HashMap::new(), false).is_err());
    let json = JsonCanvas::export(&native, &HashMap::new(), true)?;
    let exported: JsonCanvas = facet_json::from_str(&json)?;
    assert_eq!(exported.nodes[0].text.as_ref(), Some(&long));
    assert!(json.contains(r#""ctResourceReference":true"#));
    let with_extra = json.replace(
        r#""ctResourceReference":true"#,
        r#""ctResourceReference":true,"other":18446744073709551615"#,
    );
    let imported = CanvasDocument::open(JsonCanvas::import(&with_extra)?)?;
    let item = &imported.drawing().elements[0];
    assert_eq!(item.resource_address(), Some(long.as_str()));
    assert!(!item.can_edit_text());
    assert!(item.can_edit_reference());
    let next = format!("ct excalidraw icons {}", "next".repeat(61));
    let edited = imported.apply(&[CanvasAction::SelectAll, change(&next)?])?;
    let dir = tempfile::tempdir()?;
    let store = CanvasStore::new(dir.path().to_owned());
    let portable = edited.scene().excalidraw_json(&store.assets())?;
    assert!(!portable.contains(&long));
    let copy = CanvasDocument::open(CanvasScene::import_excalidraw(&portable, &store.assets())?)?;
    assert_eq!(copy.drawing(), edited.drawing());
    let saved = JsonCanvas::export(&copy, &HashMap::new(), false)?;
    assert!(saved.contains(&u64::MAX.to_string()));
    let reloaded = CanvasDocument::open(JsonCanvas::import(&saved)?)?;
    assert_eq!(
        reloaded.drawing().elements[0].resource_address(),
        Some(next.as_str())
    );
    assert!(!saved.contains(&long));
    let mut conflict = edited.scene().clone();
    set(
        conflict.elements[0].make_mut(),
        "text",
        &"changed in another editor",
    )?;
    let inconsistent = CanvasDocument::open(conflict)?;
    assert!(!inconsistent.drawing().elements[0].can_edit_reference());
    assert!(JsonCanvas::export(&inconsistent, &HashMap::new(), false).is_err());
    let visible = JsonCanvas::export(&inconsistent, &HashMap::new(), true)?;
    let prose = CanvasDocument::open(JsonCanvas::import(&visible)?)?;
    let item = &prose.drawing().elements[0];
    assert_eq!(item.text.as_deref(), Some("changed in another editor"));
    assert!(item.can_edit_text() && !item.can_edit_reference());
    assert!(visible.contains(&u64::MAX.to_string()));
    Ok(())
}

#[test]
fn a_marker_is_ignored_on_nontext_nodes_and_never_guessed_from_strings() -> Result<()> {
    let json = r#"{"nodes":[
        {"type":"file","id":"a","x":1,"y":2,"width":300,"height":100,"file":"a.md","ctResourceReference":true},
        {"type":"link","id":"b","x":1,"y":2,"width":300,"height":100,"url":"https://example.invalid","ctResourceReference":true},
        {"type":"text","id":"c","x":1,"y":2,"width":300,"height":100,"text":"ct excalidraw list","ctResourceReference":"true"},
        {"type":"text","id":"d","x":1,"y":2,"width":300,"height":100,"text":"two\nlines","ctResourceReference":true}
    ],"edges":[]}"#;
    let doc = CanvasDocument::open(JsonCanvas::import(json)?)?;
    assert!(
        doc.drawing()
            .elements
            .iter()
            .all(|item| item.resource_address().is_none())
    );
    let saved = JsonCanvas::export(&doc, &HashMap::new(), false)?;
    assert!(saved.contains(r#""ctResourceReference":"true""#));
    assert_eq!(saved.matches(r#""ctResourceReference":true"#).count(), 3);
    Ok(())
}

#[test]
fn editing_ordinary_text_cannot_activate_an_ignored_marker() -> Result<()> {
    for marker in ["true", r#""true""#, "false", r#"{"other":1}"#] {
        let json = r#"{"nodes":[{"type":"text","id":"d","x":1,"y":2,"width":300,"height":100,"text":"two\nlines","ctResourceReference":MARKER}],"edges":[]}"#.replace("MARKER", marker);
        let doc = CanvasDocument::open(JsonCanvas::import(&json)?)?;
        let edited = doc.apply(&[
            CanvasAction::SelectAll,
            CanvasAction::SetText {
                text: "plain prose".to_owned(),
            },
        ])?;
        let saved = JsonCanvas::export(&edited, &HashMap::new(), false)?;
        let copy = CanvasDocument::open(JsonCanvas::import(&saved)?)?;
        assert!(copy.drawing().elements[0].can_edit_text(), "{saved}");
        if marker != "true" {
            assert!(saved.contains(&format!(r#""ctResourceReference":{marker}"#)));
        }
    }
    Ok(())
}

#[test]
fn short_references_use_plain_text_and_keep_opaque_punctuation() -> Result<()> {
    let address = "- [label](ct   excalidraw list)";
    let doc = CanvasDocument::open(CanvasScene::blank()?)?.apply(&[insert()?, change(address)?])?;
    let mut bounds = doc.selected().unwrap().bounds;
    bounds.height = 32.;
    let short = doc.apply(&[CanvasAction::Resize { bounds }])?;
    let saved = JsonCanvas::export(&short, &HashMap::new(), true)?;
    let copy = CanvasDocument::open(JsonCanvas::import(&saved)?)?;
    let item = &copy.drawing().elements[0];
    assert_eq!(item.resource_address(), Some(address));
    assert_eq!(item.text.as_deref(), Some(address));
    assert!(!item.can_edit_text() && item.can_edit_reference());
    assert!(
        item.card.is_none(),
        "a short CT address must bypass Markdown layout"
    );
    Ok(())
}

#[test]
fn history_and_editable_exports_recover_the_entire_address() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let store = CanvasStore::new(dir.path().to_owned());
    let blank = store.create("References".parse()?, None, CanvasScene::blank()?)?;
    let inserted = store.apply(&blank, &[insert()?])?;
    let long = format!("ct excalidraw icons {}", "label&<v1>".repeat(24));
    let edited = store.apply(&inserted, &[CanvasAction::SelectAll, change(&long)?])?;
    let previous = store.change_history(&edited, CanvasHistoryAction::Undo)?;
    assert_eq!(previous.document.drawing(), inserted.document.drawing());
    let latest = store.change_history(&previous, CanvasHistoryAction::Redo)?;
    assert_eq!(latest.document.drawing(), edited.document.drawing());
    for ext in ["excalidraw", "png", "svg"] {
        let path = dir.path().join(format!("card.{ext}"));
        CancellationToken::new().with_scope(|scope| {
            store.export(
                &latest,
                &path,
                CanvasExportOptions {
                    embed_scene: ext != "excalidraw",
                    ..Default::default()
                },
                &scope,
            )
        })?;
        let copy = store.import(&path)?;
        assert_eq!(copy.document.drawing(), edited.document.drawing());
        assert_eq!(
            copy.document.drawing().elements[0].resource_address(),
            Some(long.as_str())
        );
        if ext == "svg" {
            let xml = std::fs::read_to_string(path)?;
            assert!(xml.contains(">CT</text>"));
            assert!(!xml.contains("<v1>"));
        }
    }
    Ok(())
}
