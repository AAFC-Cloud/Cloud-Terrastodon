use crate::ShellMappedEntry;
use crate::ShellPipelineShape;
use crate::saved_mapped_entry::SavedMappedEntry;
use crate::saved_pipeline_shape::SavedPipelineShape;
use crate::shell_decoded_value::ShellDecodedValue;
use crate::shell_list_view::ShellListView;
use crate::shell_projection::ShellProjection;
use crate::shell_row_selection::ShellRowSelection;
use cloud_terrastodon_app::CliOutput;
use cloud_terrastodon_azure::ArbitraryJson;
use cloud_terrastodon_azure_devops_types::AzureDevOpsBuildTimeline;
use cloud_terrastodon_registry::RegisteredShape;
use cloud_terrastodon_registry::known_thing_for_shape;
use cloud_terrastodon_registry::known_things;
use eyre::Result;
use eyre::ensure;
use eyre::eyre;
use facet::Def;
use facet::Facet;
use facet::Shape;
use facet_reflect::Peek;
use facet_value::VObject;
use facet_value::Value;
use std::collections::BTreeMap;
use std::sync::Arc;

#[cfg(test)]
mod notebook_persistence {
    use super::*;
    use crate::SelectCommand;
    use cloud_terrastodon_azure::EntraGroupId;
    use teamy_cancellation::CancellationToken;

    fn reopen(value: &CliOutput) -> Result<CliOutput> {
        let json = facet_json::to_string(&SavedNotebookValue::capture(value)?)?;
        assert!(!json.contains("discard-me"));
        facet_json::from_str::<SavedNotebookValue>(&json)?.restore()
    }

    #[test]
    fn domain_optionals_survive_record_and_column_projection() -> Result<()> {
        use cloud_terrastodon_azure::UserPrincipalName;
        #[derive(Facet)]
        struct Row {
            id: Option<EntraGroupId>,
            #[facet(rename = "userPrincipalName")]
            principal: Option<UserPrincipalName>,
        }
        CancellationToken::new().with_scope(|scope| {
            let principal: UserPrincipalName = "reviewer@example.invalid".parse()?;
            let id = EntraGroupId(uuid::Uuid::from_u128(123));
            let input = CliOutput::facet(vec![
                Row {
                    id: Some(id),
                    principal: None,
                },
                Row {
                    id: None,
                    principal: Some(principal.clone()),
                },
            ]);
            let select = |fields: Vec<String>, input| {
                SelectCommand {
                    fields,
                    each: None,
                    parallel: true,
                    throttle_limit: None,
                }
                .invoke(Some(input), &scope)
            };
            let rows = reopen(&select(
                vec!["id,".into(), "userPrincipalName".into()],
                input,
            )?)?;
            let projection = rows.renderer::<ShellProjection>().unwrap();
            let first = projection.field(Some(0), "userPrincipalName").unwrap();
            assert!(first.get::<Option<UserPrincipalName>>()?.is_none());
            let second = projection.field(Some(1), "userPrincipalName").unwrap();
            assert_eq!(
                second.get::<Option<UserPrincipalName>>()?.as_ref(),
                Some(&principal)
            );
            let ids = reopen(&select(vec!["id".into()], rows.clone_value())?)?;
            assert_eq!(
                ids.peek_facet()
                    .unwrap()
                    .get::<Vec<Option<EntraGroupId>>>()?,
                &[Some(id), None]
            );
            let names = reopen(&select(vec!["userPrincipalName".into()], rows)?)?;
            let decoded = names
                .peek_facet()
                .unwrap()
                .get::<Vec<Option<UserPrincipalName>>>()?;
            assert_eq!(decoded, &[None, Some(principal)]);
            Ok(())
        })
    }

    #[test]
    fn timeline_keeps_its_pipeline_rows() -> Result<()> {
        use crate::LimitCommand;
        use cloud_terrastodon_azure_devops_types::AzureDevOpsBuildTimelineRecord;
        use cloud_terrastodon_registry::ArbitraryBytes;
        use cloud_terrastodon_registry::arbitrary_from_bytes;
        use std::num::NonZeroUsize;

        let mut first: AzureDevOpsBuildTimelineRecord =
            arbitrary_from_bytes(&mut ArbitraryBytes::new(vec![0; 256]))?;
        first.name = "Build".into();
        let mut second = first.clone();
        second.name = "discard-me".into();
        second.id = "00000000-0000-0000-0000-000000000002".parse()?;
        let timeline = Arc::new(AzureDevOpsBuildTimeline {
            id: "00000000-0000-0000-0000-000000000021".parse()?,
            change_id: Some(23),
            last_changed_by: None,
            last_changed_on: None,
            records: vec![first.clone(), second],
            url: None,
        });
        let input =
            CliOutput::facet_with_pipeline_rows(Arc::clone(&timeline), |value| &value.records);
        let json = facet_json::to_string(&SavedNotebookValue::capture(&input)?)?;
        let output = facet_json::from_str::<SavedNotebookValue>(&json)?.restore()?;
        let whole = output
            .peek_facet()
            .unwrap()
            .get::<Arc<AzureDevOpsBuildTimeline>>()?;
        assert_eq!(whole, &timeline);
        let records = output
            .peek_facet_rows()
            .unwrap()
            .get::<Vec<AzureDevOpsBuildTimelineRecord>>()?;
        assert_eq!(records, &timeline.records);
        CancellationToken::new().with_scope(|scope| {
            let limited = LimitCommand {
                count: NonZeroUsize::MIN,
            }
            .invoke(Some(output), &scope)?;
            let visible = reopen(&limited)?;
            let retained = visible
                .peek_facet()
                .unwrap()
                .get::<Vec<AzureDevOpsBuildTimelineRecord>>()?;
            assert_eq!(retained, &[first]);
            Ok(())
        })
    }

    #[test]
    fn primitives_and_dynamic_values_have_registered_decoders() -> Result<()> {
        fn check<T>(value: T) -> Result<()>
        where
            T: Facet<'static> + Send + Sync + std::fmt::Debug + PartialEq + Clone + 'static,
        {
            let decoded = reopen(&CliOutput::facet(value.clone()))?;
            assert_eq!(decoded.peek_facet().unwrap().get::<T>()?, &value);
            Ok(())
        }
        check(8u16)?;
        check(vec![true, false])?;
        check(Vec::<Option<bool>>::new())?;
        check(Value::from("value"))?;
        check(std::result::Result::<Value, String>::Ok(Value::from(
            "value",
        )))?;
        check(std::result::Result::<Value, String>::Err("failed".into()))
    }

    #[test]
    fn selected_fields_survive_without_source() -> Result<()> {
        #[derive(Facet)]
        struct Row {
            id: EntraGroupId,
            enabled: Option<bool>,
            secret: String,
        }
        CancellationToken::new().with_scope(|scope| {
            let id = EntraGroupId(uuid::Uuid::from_u128(3));
            let row = || Row {
                id,
                enabled: Some(true),
                secret: "discard-me".into(),
            };
            let select = |fields: Vec<String>, input| {
                SelectCommand {
                    fields,
                    each: None,
                    parallel: true,
                    throttle_limit: None,
                }
                .invoke(Some(input), &scope)
            };
            let views = select(
                vec!["id,".into(), "enabled".into()],
                CliOutput::facet(vec![row(), row()]),
            )?;
            let restored = reopen(&views)?;
            let projection = restored.renderer::<ShellProjection>().unwrap();
            assert!(projection.field(Some(0), "secret").is_none());
            assert_eq!(
                *projection
                    .field(Some(0), "id")
                    .unwrap()
                    .get::<EntraGroupId>()?,
                id
            );
            let first = projection.row(0)?;
            assert_eq!(
                *select(vec!["enabled".into()], first)?
                    .peek_facet()
                    .unwrap()
                    .get::<Option<bool>>()?,
                Some(true)
            );
            let column = select(vec!["id".into()], restored)?;
            let typed = reopen(&column)?;
            assert_eq!(
                typed.peek_facet().unwrap().get::<Vec<EntraGroupId>>()?,
                &[id, id]
            );
            Ok(())
        })
    }

    #[test]
    fn selected_rows_and_mapped_metadata_survive() -> Result<()> {
        CancellationToken::new().with_scope(|scope| {
            let rows = CliOutput::facet(vec!["kept".to_owned(), "discard-me".to_owned()]);
            let filtered = ShellRowSelection::range(rows, |_| 0..1, &scope)?;
            let visible = reopen(&filtered)?;
            assert_eq!(
                visible.peek_facet().unwrap().get::<Vec<String>>()?,
                &["kept"]
            );
            let mapped = CliOutput::facet(vec![ShellMappedEntry {
                key: Value::from("k"),
                value: Value::from(facet_value::VArray::new()),
                key_account: None,
                key_shape: Some(String::SHAPE),
                value_shape: Some(ShellPipelineShape::Projection {
                    fields: vec![("id".into(), EntraGroupId::SHAPE)],
                    list: true,
                }),
            }]);
            let output = reopen(&mapped)?;
            let entry = &output
                .peek_facet()
                .unwrap()
                .get::<Vec<ShellMappedEntry>>()?[0];
            assert_eq!(entry.key_shape, Some(String::SHAPE));
            let Some(ShellPipelineShape::Projection { fields, list: true }) = &entry.value_shape
            else {
                eyre::bail!("Missing projected list shape");
            };
            assert_eq!(fields[0].1, EntraGroupId::SHAPE);
            Ok(())
        })
    }
}

/// Serialized payload without presentation closures or authority to execute.
#[derive(Clone, Debug, Facet)]
#[repr(u8)]
pub enum SavedNotebookValue {
    Typed {
        shape: RegisteredShape,
        json: ArbitraryJson,
    },
    Records {
        shape: SavedPipelineShape,
        rows: Vec<BTreeMap<String, ArbitraryJson>>,
    },
    Mapped {
        list: bool,
        entries: Vec<SavedMappedEntry>,
    },
}

impl SavedNotebookValue {
    fn decodable(shape: &'static Shape) -> Result<RegisteredShape> {
        ensure!(
            known_thing_for_shape(shape).is_some_and(|thing| thing.can_build_shared()),
            "No registered notebook decoder for {shape}"
        );
        SavedPipelineShape::registered(shape)
    }

    pub fn capture(output: &CliOutput) -> Result<Self> {
        ensure!(
            crate::shell_stream::handle(output).is_none(),
            "Cannot save a live stream"
        );
        let peek = output
            .peek_facet()
            .ok_or_else(|| eyre!("No structured value to save"))?;
        let list = ShellListView::new(peek);
        if let Some(projection) = output.renderer::<ShellProjection>() {
            match &projection.shape {
                ShellPipelineShape::Projection { fields, list: many } => {
                    for (_, field) in fields {
                        Self::decodable(field)?;
                    }
                    let count = if *many {
                        list.ok_or_else(|| eyre!("Missing projected list"))?.len()
                    } else {
                        1
                    };
                    let mut rows = Vec::with_capacity(count);
                    for i in 0..count {
                        let mut row = BTreeMap::new();
                        for (name, _) in fields {
                            let field = projection
                                .field(many.then_some(i), name)
                                .ok_or_else(|| eyre!("Missing projected field {name}"))?;
                            row.insert(name.clone(), ArbitraryJson::try_from_peek(field)?);
                        }
                        rows.push(row);
                    }
                    return Ok(Self::Records {
                        shape: SavedPipelineShape::capture(&projection.shape)?,
                        rows,
                    });
                }
                ShellPipelineShape::List(item) => {
                    let count = list.ok_or_else(|| eyre!("Missing projected list"))?.len();
                    let mut json = Vec::with_capacity(count);
                    for i in 0..count {
                        let row = projection.row(i)?;
                        json.push(ArbitraryJson::try_from_peek(
                            row.peek_facet()
                                .ok_or_else(|| eyre!("Missing projected item"))?,
                        )?);
                    }
                    return Self::list(item, json);
                }
                ShellPipelineShape::Serialized(item) => {
                    return Ok(Self::Typed {
                        shape: Self::decodable(item)?,
                        json: ArbitraryJson::try_from_peek(peek)?,
                    });
                }
                _ => {
                    eyre::bail!("Unsupported projected shape");
                }
            }
        }
        if let Some(selection) = output.renderer::<ShellRowSelection>() {
            let count = list.ok_or_else(|| eyre!("Missing selected rows"))?.len();
            let rows = (0..count).map(|i| {
                selection
                    .peek(i)
                    .ok_or_else(|| eyre!("Missing selected item"))
            });
            if selection.item == ShellMappedEntry::SHAPE {
                return Self::mapped(rows);
            }
            return Self::list(
                selection.item,
                rows.map(|r| ArbitraryJson::try_from_peek(r?))
                    .collect::<Result<_>>()?,
            );
        }
        if let Ok(entry) = peek.get::<ShellMappedEntry>() {
            return Ok(Self::Mapped {
                list: false,
                entries: vec![SavedMappedEntry::capture(entry)?],
            });
        }
        if peek.shape() == Vec::<ShellMappedEntry>::SHAPE {
            return Self::mapped(list.ok_or_else(|| eyre!("Expected mapped rows"))?.iter());
        }
        Ok(Self::Typed {
            shape: Self::decodable(peek.shape())?,
            json: ArbitraryJson::try_from_peek(peek)?,
        })
    }

    fn mapped<'a>(rows: impl Iterator<Item = Result<Peek<'a, 'static>>>) -> Result<Self> {
        Ok(Self::Mapped {
            list: true,
            entries: rows
                .map(|row| SavedMappedEntry::capture(row?.get::<ShellMappedEntry>()?))
                .collect::<Result<_>>()?,
        })
    }

    fn list(item: &'static Shape, rows: Vec<ArbitraryJson>) -> Result<Self> {
        let shape = known_things()
            .into_iter()
            .find(|thing| {
                thing.can_build_shared()
                    && matches!(thing.shape.def,Def::List(list) if list.t()==item)
                    && thing.shape.type_identifier == "Vec"
            })
            .map(|thing| thing.shape)
            .ok_or_else(|| eyre!("No registered vector for {item}"))?;
        Ok(Self::Typed {
            shape: Self::decodable(shape)?,
            json: ArbitraryJson::try_from_facet(&rows)?,
        })
    }

    fn decode(shape: &'static Shape, json: &str) -> Result<CliOutput> {
        if shape == Arc::<AzureDevOpsBuildTimeline>::SHAPE {
            let timeline: Arc<AzureDevOpsBuildTimeline> = facet_json::from_str(json)?;
            return Ok(CliOutput::facet_with_pipeline_rows(timeline, |value| {
                &value.records
            }));
        }
        if let Some(thing) = known_thing_for_shape(shape).filter(|t| t.can_build_shared()) {
            let value = thing.build_shared_with(|partial| {
                Ok(facet_json::from_slice_into(json.as_bytes(), partial)?)
            })?;
            return Ok(CliOutput::new(ShellDecodedValue(value)));
        }
        eyre::bail!("No registered notebook decoder for {shape}");
    }

    pub fn restore(self) -> Result<CliOutput> {
        match self {
            Self::Typed { shape, json } => Self::decode(shape.shape(), json.as_ref()),
            Self::Mapped { list, entries } => {
                let mut rows: Vec<_> = entries.into_iter().map(SavedMappedEntry::restore).collect();
                if list {
                    Ok(CliOutput::facet(rows))
                } else {
                    ensure!(rows.len() == 1, "Expected one mapped entry");
                    Ok(CliOutput::facet(rows.remove(0)))
                }
            }
            Self::Records { shape, rows } => {
                let shape = shape.restore();
                let ShellPipelineShape::Projection { fields, list } = &shape else {
                    eyre::bail!("Expected projected schema");
                };
                ensure!(*list || rows.len() == 1, "Expected one projected record");
                let mut decoded = Vec::new();
                let mut visible = Vec::new();
                for mut row in rows {
                    let mut typed = BTreeMap::new();
                    let mut record = VObject::new();
                    for (name, ty) in fields {
                        let json = row
                            .remove(name)
                            .ok_or_else(|| eyre!("Missing saved field {name}"))?;
                        typed.insert(name.clone(), Self::decode(ty, json.as_ref())?);
                        record.insert(name.as_str(), facet_json::from_str::<Value>(json.as_ref())?);
                    }
                    ensure!(row.is_empty(), "Unexpected saved fields");
                    decoded.push(typed);
                    visible.push(Value::from(record));
                }
                let visible = if *list {
                    CliOutput::facet(visible)
                } else {
                    CliOutput::facet(visible.remove(0))
                };
                Ok(ShellProjection::detached(visible, shape, decoded))
            }
        }
    }
}
