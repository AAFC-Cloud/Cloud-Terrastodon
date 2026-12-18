use crate::CallerPrincipal;
use crate::LiveHandleId;
use crate::ResourceCapabilityRight;
use crate::ResourceKind;
use eyre::Result;
use facet::Facet;
use facet_reflect::HasFields;
use facet_reflect::Peek;

/// Resource identity, ownership and rights at the time of observation.
#[derive(Debug, Clone, PartialEq, Eq, Facet)]
#[cfg_attr(debug_assertions, facet(deny_unknown_fields))]
pub struct ResourceDescriptor {
    pub kind: ResourceKind,
    pub id: String,
    pub owner: CallerPrincipal,
    #[facet(default)]
    pub live_handle_id: Option<LiveHandleId>,
    #[facet(default)]
    pub generation: u64,
    #[facet(default)]
    pub rights: Vec<ResourceCapabilityRight>,
    #[facet(default)]
    pub required_rights: Vec<ResourceCapabilityRight>,
    #[facet(default)]
    pub revoked: bool,
    #[facet(default)]
    pub label: Option<String>,
}

cloud_terrastodon_registry::register_thing!(ResourceDescriptor);

impl ResourceDescriptor {
    pub(crate) fn may_contain(shape: &'static facet::Shape) -> bool {
        crate::collect_argument_shapes(shape).contains(
            &cloud_terrastodon_registry::canonical_operation_name(Self::SHAPE),
        )
    }

    /// Follow typed references, including keys and active variant payloads.
    /// Arbitrary JSON resembling a descriptor cannot mint a live lease.
    pub fn collect_from(root: Peek<'_, '_>) -> Result<Vec<Self>> {
        if !Self::may_contain(root.shape()) {
            return Ok(Vec::new());
        }
        let mut found = Vec::new();
        let mut pending = vec![(root, 0usize)];
        while let Some((value, depth)) = pending.pop() {
            eyre::ensure!(depth < 128, "Resource nesting limit exceeded");
            let mut push = |child| pending.push((child, depth + 1));
            if value.shape().is_type::<Self>() {
                let resource = value.get::<Self>()?;
                if !found.contains(resource) {
                    found.push(resource.clone());
                }
            } else if let Ok(option) = value.into_option() {
                if let Some(inner) = option.value() {
                    push(inner);
                }
            } else if let Ok(pointer) = value.into_pointer() {
                if let Some(inner) = pointer.borrow_inner() {
                    push(inner);
                }
            } else if let Ok(record) = value.into_struct() {
                for (_, field) in record.fields() {
                    push(field);
                }
            } else if let Ok(variant) = value.into_enum() {
                for index in 0..variant.active_variant()?.data.fields.len() {
                    if let Some(field) = variant.field(index)? {
                        push(field);
                    }
                }
            } else if let Ok(list) = value.into_list_like() {
                for item in list.iter() {
                    push(item);
                }
            } else if let Ok(map) = value.into_map() {
                for (key, item) in map.iter() {
                    push(key);
                    push(item);
                }
            } else if let Ok(set) = value.into_set() {
                for item in set.iter() {
                    push(item);
                }
            }
        }
        Ok(found)
    }
}
