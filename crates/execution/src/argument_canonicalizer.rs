use crate::ArgumentPresentationChoice;
use crate::CanonicalOperationArguments;
use crate::CanonicalizedArgument;
use crate::CanonicalizedOperationArguments;
use crate::CloudTerrastodonExecutor;
use crate::ExecutionFuture;
use crate::PresentedArgumentSlot;
use crate::PresentedOperationArguments;
use cloud_terrastodon_auth_types::CloudTerrastodonAccountArgument;
use cloud_terrastodon_azure_devops_types::AzureDevOpsOrganizationUrl;
use cloud_terrastodon_registry::Thing;
use cloud_terrastodon_registry::canonical_operation_name;
use cloud_terrastodon_registry::describe_shape;
use cloud_terrastodon_registry::registered_contracts;
use eyre::Result;
use eyre::WrapErr;
use eyre::ensure;
use eyre::eyre;
use facet::Def;
use facet::Facet;
use facet::Field;
use facet::Shape;
use facet::StructKind;
use facet::Type;
use facet::UserType;
use facet::Variant;
use facet_reflect::HasFields;
use facet_reflect::Peek;
use facet_reflect::PeekEnum;
use facet_reflect::PeekStruct;
use facet_value::VArray;
use facet_value::VObject;
use facet_value::Value;
use std::collections::BTreeMap;
use std::collections::BTreeSet;
use std::collections::HashMap;
use std::collections::HashSet;
use std::fmt;
use std::sync::LazyLock;

/// Local-only argument canonicalizer entrypoint attached to a registered `Thing`.
///
/// Collect the transitive canonical Facet type names reachable from an
/// operation's argument `Shape` (including flattened and nested fields).
pub fn collect_argument_shapes(root: &'static Shape) -> Vec<String> {
    fn visit(
        shape: &'static Shape,
        visited: &mut HashSet<*const Shape>,
        names: &mut BTreeSet<String>,
    ) {
        if !visited.insert(shape as *const Shape) {
            return;
        }
        names.insert(canonical_operation_name(shape));
        match shape.def {
            Def::Option(option) => visit(option.t(), visited, names),
            Def::Pointer(pointer) => {
                if let Some(pointee) = pointer.pointee() {
                    visit(pointee, visited, names);
                }
            }
            Def::List(list) => visit(list.t(), visited, names),
            Def::Array(array) => visit(array.t(), visited, names),
            Def::Slice(slice) => visit(slice.t(), visited, names),
            Def::Set(set) => visit(set.t(), visited, names),
            Def::Map(map) => {
                visit(map.k(), visited, names);
                visit(map.v(), visited, names);
            }
            _ => {}
        }
        match shape.ty {
            Type::User(UserType::Struct(record)) => {
                for field in record.fields {
                    visit(field.shape(), visited, names);
                }
            }
            Type::User(UserType::Enum(enumeration)) => {
                for variant in enumeration.variants {
                    for field in variant.data.fields {
                        visit(field.shape(), visited, names);
                    }
                }
            }
            _ => {}
        }
    }

    let mut visited = HashSet::new();
    let mut names = BTreeSet::new();
    visit(root, &mut visited, &mut names);
    names.into_iter().collect()
}

/// Implementations inspect `Peek<'_, '_>` synchronously and return a future that
/// resolves only local metadata (never acquiring credentials or making network calls).
pub type ArgumentCanonicalizeFn =
    for<'mem, 'facet, 'a> fn(
        Peek<'mem, 'facet>,
        &'a CloudTerrastodonExecutor,
    ) -> ExecutionFuture<'a, CanonicalizedArgument>;

/// Contract attaching a local-only canonicalizer and presenter to a selector `Thing`.
pub struct ArgumentCanonicalizer {
    target_shape: &'static Shape,
    canonicalize: ArgumentCanonicalizeFn,
}

impl fmt::Debug for ArgumentCanonicalizer {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ArgumentCanonicalizer")
            .field("target", &describe_shape(self.target_shape))
            .finish_non_exhaustive()
    }
}

impl ArgumentCanonicalizer {
    /// Construct a canonicalizer contract targeting `T::SHAPE`.
    #[doc(hidden)]
    #[must_use]
    pub const fn new<T: Facet<'static> + 'static>(canonicalize: ArgumentCanonicalizeFn) -> Self {
        Self {
            target_shape: T::SHAPE,
            canonicalize,
        }
    }

    /// Synchronously materialize an owned `T` from a reflected `Peek` so that
    /// `Peek<'_, '_>` never crosses an `.await` boundary and lifetime-carrying
    /// selector types (such as `AzureTenantArgument<'static>`) work uniformly.
    #[doc(hidden)]
    pub fn extract_input<T: Facet<'static> + 'static>(peek: Peek<'_, '_>) -> Result<T> {
        ensure!(
            peek.shape().is_shape(T::SHAPE),
            "argument canonicalizer for {} received unexpected shape {}",
            std::any::type_name::<T>(),
            describe_shape(peek.shape()),
        );
        let json = facet_json::peek_to_string(peek).wrap_err_with(|| {
            format!(
                "serializing {} for argument canonicalization",
                std::any::type_name::<T>()
            )
        })?;
        facet_json::from_str(&json).wrap_err_with(|| {
            format!(
                "materializing {} for argument canonicalization",
                std::any::type_name::<T>()
            )
        })
    }

    fn contracts() -> Result<&'static HashMap<&'static Shape, &'static Self>> {
        static CONTRACTS: LazyLock<Result<HashMap<&Shape, &ArgumentCanonicalizer>>> =
            LazyLock::new(|| {
                let mut map = HashMap::new();
                for entry in registered_contracts::<ArgumentCanonicalizer>() {
                    let (thing, canonicalizer): (&Thing, &ArgumentCanonicalizer) = entry?;
                    ensure!(
                        thing.shape.is_shape(canonicalizer.target_shape),
                        "argument canonicalizer binds {}, but its contract targets {thing}",
                        describe_shape(canonicalizer.target_shape),
                    );
                    ensure!(
                        map.insert(thing.shape, canonicalizer).is_none(),
                        "multiple argument canonicalizers registered for {thing}"
                    );
                }
                Ok(map)
            });
        CONTRACTS.as_ref().map_err(|error| eyre!("{error:#}"))
    }

    /// Look up the registered canonicalizer for `shape`, if one exists.
    pub fn for_shape(shape: &'static Shape) -> Result<Option<&'static Self>> {
        Ok(Self::contracts()?.get(shape).copied())
    }
}

/// Register a local-only argument canonicalizer and presenter for a registered `Thing`.
///
/// The canonicalizer function must have the signature:
/// `for<'a> fn($ty, &'a CloudTerrastodonExecutor) -> ExecutionFuture<'a, CanonicalizedArgument>`.
#[macro_export]
macro_rules! register_argument_canonicalizer {
    ($ty:ty, $canonicalize:path $(,)?) => {
        const _: () = {
            fn run<'mem, 'facet, 'a>(
                peek: $crate::Peek<'mem, 'facet>,
                executor: &'a $crate::CloudTerrastodonExecutor,
            ) -> $crate::ExecutionFuture<'a, $crate::CanonicalizedArgument> {
                match $crate::ArgumentCanonicalizer::extract_input::<$ty>(peek) {
                    ::std::result::Result::Ok(owned) => $canonicalize(owned, executor),
                    ::std::result::Result::Err(error) => {
                        ::std::boxed::Box::pin(async move { ::std::result::Result::Err(error) })
                    }
                }
            }

            #[$crate::__linkme::distributed_slice($crate::__registry::CONTRACT_REGISTRATION_POINTS)]
            #[linkme(crate = $crate::__linkme)]
            static ARGUMENT_CANONICALIZER: $crate::__registry::ContractRegistration =
                $crate::__registry::ContractRegistration::of::<$ty, _>(
                    &$crate::ArgumentCanonicalizer::new::<$ty>(run),
                    $crate::__registry::RegistrationSite::new(::core::file!(), ::core::line!()),
                );
        };
    };
}

/// Synchronously walk a reflected argument value and return a future that resolves
/// its canonical structural representation alongside per-argument presentation slots.
///
/// Reflection finishes before the returned future is created so `Peek<'_, '_>`
/// never crosses an `.await` point.
pub fn start_canonicalizing_arguments<'a>(
    arguments: Peek<'_, '_>,
    executor: &'a CloudTerrastodonExecutor,
) -> ExecutionFuture<'a, CanonicalizedOperationArguments> {
    let resources = crate::ResourceDescriptor::collect_from(arguments);
    let planned = plan_canonical_node(arguments, &[], executor);
    Box::pin(async move {
        let node = planned?;
        let (value, slots) = resolve_pending_node(node).await?;
        Ok(CanonicalizedOperationArguments {
            resources: resources?,
            canonical: CanonicalOperationArguments::new(value),
            presented: PresentedOperationArguments { slots },
        })
    })
}

enum PendingCanonicalNode<'a> {
    Value(Value),
    Custom {
        path: Vec<String>,
        future: ExecutionFuture<'a, CanonicalizedArgument>,
    },
    /// Each entry stores `(field_name, flattened, child_node)`.
    Object(Vec<(String, bool, PendingCanonicalNode<'a>)>),
    Array(Vec<PendingCanonicalNode<'a>>),
}

fn plan_canonical_node<'a>(
    peek: Peek<'_, '_>,
    path: &[String],
    executor: &'a CloudTerrastodonExecutor,
) -> Result<PendingCanonicalNode<'a>> {
    if let Some(canonicalizer) = ArgumentCanonicalizer::for_shape(peek.shape())? {
        let future = (canonicalizer.canonicalize)(peek, executor);
        return Ok(PendingCanonicalNode::Custom {
            path: path.to_vec(),
            future,
        });
    }

    if peek.shape().effective_proxy(Some("json")).is_some()
        || peek.scalar_type().is_some()
        || matches!(peek.shape().def, Def::Scalar | Def::DynamicValue(_))
    {
        return Ok(PendingCanonicalNode::Value(peek_to_canonical_value(peek)?));
    }

    if let Ok(option) = peek.into_option() {
        return match option.value() {
            Some(inner) => plan_canonical_node(inner, path, executor),
            None => Ok(PendingCanonicalNode::Value(Value::NULL)),
        };
    }

    if let Ok(pointer) = peek.into_pointer() {
        if let Some(inner) = pointer.borrow_inner() {
            return plan_canonical_node(inner, path, executor);
        }
        return Ok(PendingCanonicalNode::Value(peek_to_canonical_value(peek)?));
    }

    if let Ok(record) = peek.into_struct() {
        return plan_struct(peek, record, path, executor);
    }

    if let Ok(enumeration) = peek.into_enum() {
        return plan_enum(peek, enumeration, path, executor);
    }

    if let Ok(list) = peek.into_list_like() {
        if list.as_bytes().is_some() {
            return Ok(PendingCanonicalNode::Value(peek_to_canonical_value(peek)?));
        }
        let mut items = Vec::with_capacity(list.len());
        for (index, item) in list.iter().enumerate() {
            let mut item_path = path.to_vec();
            item_path.push(index.to_string());
            items.push(plan_canonical_node(item, &item_path, executor)?);
        }
        return Ok(PendingCanonicalNode::Array(items));
    }

    if let Ok(set) = peek.into_set() {
        let mut items = Vec::with_capacity(set.len());
        for (index, item) in set.iter().enumerate() {
            let mut item_path = path.to_vec();
            item_path.push(index.to_string());
            items.push(plan_canonical_node(item, &item_path, executor)?);
        }
        return Ok(PendingCanonicalNode::Array(items));
    }

    if let Ok(map) = peek.into_map() {
        let mut keyed_entries = Vec::with_capacity(map.len());
        for (key_peek, value_peek) in map.iter() {
            let key = map_key_string(key_peek)?;
            keyed_entries.push((key, value_peek));
        }
        keyed_entries.sort_by(|(left, _), (right, _)| left.cmp(right));
        let mut entries = Vec::with_capacity(keyed_entries.len());
        for (key, value_peek) in keyed_entries {
            let mut child_path = path.to_vec();
            child_path.push(key.clone());
            let node = plan_canonical_node(value_peek, &child_path, executor)?;
            entries.push((key, false, node));
        }
        return Ok(PendingCanonicalNode::Object(entries));
    }

    Ok(PendingCanonicalNode::Value(peek_to_canonical_value(peek)?))
}

fn plan_struct<'a>(
    peek: Peek<'_, '_>,
    record: PeekStruct<'_, '_>,
    path: &[String],
    executor: &'a CloudTerrastodonExecutor,
) -> Result<PendingCanonicalNode<'a>> {
    if peek.shape().is_metadata_container() {
        for (field, field_peek) in record.fields() {
            if !field.is_metadata() {
                return plan_field_value(&field, field_peek, path, executor);
            }
        }
    }

    match record.ty().kind {
        StructKind::Unit => Ok(PendingCanonicalNode::Value(peek_to_canonical_value(peek)?)),
        StructKind::Tuple | StructKind::TupleStruct => {
            if peek.shape().is_transparent() && record.field_count() == 1 {
                let inner = record
                    .field(0)
                    .wrap_err("reading transparent tuple struct inner field")?;
                let field = &record.ty().fields[0];
                return plan_field_value(field, inner, path, executor);
            }
            let mut items = Vec::with_capacity(record.field_count());
            for (index, (field, field_peek)) in record.fields().enumerate() {
                if field.is_metadata() || field.should_skip_serializing_unconditional() {
                    continue;
                }
                let mut item_path = path.to_vec();
                item_path.push(index.to_string());
                items.push(plan_field_value(&field, field_peek, &item_path, executor)?);
            }
            Ok(PendingCanonicalNode::Array(items))
        }
        StructKind::Struct => Ok(PendingCanonicalNode::Object(plan_named_fields(
            &record, path, executor,
        )?)),
    }
}

fn plan_enum<'a>(
    peek: Peek<'_, '_>,
    enumeration: PeekEnum<'_, '_>,
    path: &[String],
    executor: &'a CloudTerrastodonExecutor,
) -> Result<PendingCanonicalNode<'a>> {
    let variant = enumeration
        .active_variant()
        .wrap_err("reading active enum variant during argument canonicalization")?;

    if peek.shape().is_cow() {
        if let Some(inner) = enumeration
            .field(0)
            .wrap_err("reading Cow enum payload during argument canonicalization")?
        {
            return plan_canonical_node(inner, path, executor);
        }
        return Ok(PendingCanonicalNode::Value(peek_to_canonical_value(peek)?));
    }

    if variant.data.kind == StructKind::Unit || peek.shape().is_numeric() || variant.is_other() {
        return Ok(PendingCanonicalNode::Value(peek_to_canonical_value(peek)?));
    }

    let variant_name = variant.effective_name().to_owned();
    let untagged = peek.shape().is_untagged() || variant.has_builtin_attr("untagged");
    let tag = peek.shape().get_tag_attr();
    let content = peek.shape().get_content_attr();

    if untagged {
        return plan_enum_payload(enumeration, variant, path, executor);
    }

    match (tag, content) {
        (Some(tag_key), None) => {
            let mut entries = vec![(
                tag_key.to_owned(),
                false,
                PendingCanonicalNode::Value(Value::from(variant_name.as_str())),
            )];
            match variant.data.kind {
                StructKind::Struct => {
                    entries.extend(plan_named_fields(&enumeration, path, executor)?);
                }
                StructKind::Tuple | StructKind::TupleStruct if variant.data.fields.len() == 1 => {
                    if let Some(inner) = enumeration
                        .field(0)
                        .wrap_err("reading internally-tagged enum newtype payload")?
                    {
                        let node = plan_canonical_node(inner, path, executor)?;
                        entries.push((variant_name, true, node));
                    }
                }
                _ => {
                    return Ok(PendingCanonicalNode::Value(peek_to_canonical_value(peek)?));
                }
            }
            Ok(PendingCanonicalNode::Object(entries))
        }
        (Some(tag_key), Some(content_key)) => {
            let mut content_path = path.to_vec();
            content_path.push(content_key.to_owned());
            let payload = plan_enum_payload(enumeration, variant, &content_path, executor)?;
            Ok(PendingCanonicalNode::Object(vec![
                (
                    tag_key.to_owned(),
                    false,
                    PendingCanonicalNode::Value(Value::from(variant_name.as_str())),
                ),
                (content_key.to_owned(), false, payload),
            ]))
        }
        (None, Some(_)) => Ok(PendingCanonicalNode::Value(peek_to_canonical_value(peek)?)),
        (None, None) => {
            let mut variant_path = path.to_vec();
            variant_path.push(variant_name.clone());
            let payload = plan_enum_payload(enumeration, variant, &variant_path, executor)?;
            Ok(PendingCanonicalNode::Object(vec![(
                variant_name,
                false,
                payload,
            )]))
        }
    }
}

fn plan_enum_payload<'a>(
    enumeration: PeekEnum<'_, '_>,
    variant: &'static Variant,
    path: &[String],
    executor: &'a CloudTerrastodonExecutor,
) -> Result<PendingCanonicalNode<'a>> {
    match variant.data.kind {
        StructKind::Unit => Ok(PendingCanonicalNode::Value(Value::from(
            variant.effective_name(),
        ))),
        StructKind::Struct => Ok(PendingCanonicalNode::Object(plan_named_fields(
            &enumeration,
            path,
            executor,
        )?)),
        StructKind::Tuple | StructKind::TupleStruct => {
            let fields = variant.data.fields;
            if fields.len() == 1 {
                let inner = enumeration
                    .field(0)
                    .wrap_err("reading single-field enum variant payload")?
                    .ok_or_else(|| {
                        eyre!("enum variant reported one field but field 0 was missing")
                    })?;
                plan_field_value(&fields[0], inner, path, executor)
            } else {
                let mut items = Vec::with_capacity(fields.len());
                for (index, field) in fields.iter().enumerate() {
                    let inner = enumeration
                        .field(index)
                        .wrap_err("reading tuple enum variant payload")?
                        .ok_or_else(|| {
                            eyre!("enum variant field {index} was missing during canonicalization")
                        })?;
                    let mut item_path = path.to_vec();
                    item_path.push(index.to_string());
                    items.push(plan_field_value(field, inner, &item_path, executor)?);
                }
                Ok(PendingCanonicalNode::Array(items))
            }
        }
    }
}

fn plan_named_fields<'a, 'mem, 'facet, T>(
    container: &T,
    path: &[String],
    executor: &'a CloudTerrastodonExecutor,
) -> Result<Vec<(String, bool, PendingCanonicalNode<'a>)>>
where
    T: HasFields<'mem, 'facet>,
{
    let mut entries = Vec::new();
    for (field, field_peek) in container.fields() {
        if field.is_metadata() {
            continue;
        }
        // SAFETY: `field_peek` was yielded alongside `field` by `container.fields()`,
        // so `field_peek.data()` points to a valid initialized value of `field`'s type.
        if unsafe { field.should_skip_serializing(field_peek.data()) } {
            continue;
        }
        let field_name = field.effective_name().to_owned();
        if field.is_flattened() {
            let node = plan_canonical_node(field_peek, path, executor)?;
            entries.push((field_name, true, node));
        } else {
            let mut child_path = path.to_vec();
            child_path.push(field_name.clone());
            let node = plan_field_value(&field, field_peek, &child_path, executor)?;
            entries.push((field_name, false, node));
        }
    }
    Ok(entries)
}

fn plan_field_value<'a>(
    field: &Field,
    field_peek: Peek<'_, '_>,
    path: &[String],
    executor: &'a CloudTerrastodonExecutor,
) -> Result<PendingCanonicalNode<'a>> {
    if ArgumentCanonicalizer::for_shape(field_peek.shape())?.is_some() {
        return plan_canonical_node(field_peek, path, executor);
    }
    if let Some(proxy_def) = field.effective_proxy(Some("json")) {
        let proxied = field_peek.custom_serialization_with_proxy(proxy_def)?;
        let value = proxied.with_peek(peek_to_canonical_value)?;
        return Ok(PendingCanonicalNode::Value(value));
    }
    plan_canonical_node(field_peek, path, executor)
}

fn peek_to_canonical_value(peek: Peek<'_, '_>) -> Result<Value> {
    let json = facet_json::peek_to_string(peek)
        .wrap_err("serializing reflected argument value for canonicalization")?;
    facet_json::from_str(&json).wrap_err("decoding canonical argument JSON value")
}

fn map_key_string(key_peek: Peek<'_, '_>) -> Result<String> {
    if let Some(key) = key_peek.as_str() {
        return Ok(key.to_owned());
    }
    let value = peek_to_canonical_value(key_peek)?;
    if let Some(key) = value.as_string() {
        return Ok(key.as_str().to_owned());
    }
    facet_json::to_string(&value).wrap_err("formatting canonical map key")
}

fn resolve_pending_node<'a>(
    node: PendingCanonicalNode<'a>,
) -> ExecutionFuture<'a, (Value, Vec<PresentedArgumentSlot>)> {
    Box::pin(async move {
        match node {
            PendingCanonicalNode::Value(value) => Ok((value, Vec::new())),
            PendingCanonicalNode::Custom { path, future } => {
                let canonicalized = future.await?;
                let slots = canonicalized
                    .slots
                    .into_iter()
                    .map(|slot| slot.with_path_prefix(&path))
                    .collect();
                Ok((canonicalized.value, slots))
            }
            PendingCanonicalNode::Array(items) => {
                let mut array = VArray::with_capacity(items.len());
                let mut slots = Vec::new();
                for item in items {
                    let (value, item_slots) = resolve_pending_node(item).await?;
                    array.push(value);
                    slots.extend(item_slots);
                }
                Ok((array.into_value(), slots))
            }
            PendingCanonicalNode::Object(entries) => {
                let mut resolved = BTreeMap::new();
                let mut slots = Vec::new();
                for (key, flattened, child) in entries {
                    let (value, child_slots) = resolve_pending_node(child).await?;
                    slots.extend(child_slots);
                    if flattened {
                        if let Some(object) = value.as_object() {
                            for (inner_key, inner_value) in object.iter() {
                                resolved.insert(inner_key.as_str().to_owned(), inner_value.clone());
                            }
                        } else if !value.is_null() {
                            resolved.insert(key, value);
                        }
                    } else {
                        resolved.insert(key, value);
                    }
                }
                let mut object = VObject::with_capacity(resolved.len());
                for (key, value) in resolved {
                    object.insert(key, value);
                }
                Ok((object.into_value(), slots))
            }
        }
    })
}

fn canonicalize_account_argument<'a>(
    argument: CloudTerrastodonAccountArgument,
    executor: &'a CloudTerrastodonExecutor,
) -> ExecutionFuture<'a, CanonicalizedArgument> {
    Box::pin(async move {
        if let Some(profile) = executor.lookup_account_metadata(&argument)? {
            let canonical_id = profile.id.to_string();
            let alias = profile.alias.to_string();
            let slot = PresentedArgumentSlot {
                path: Vec::new(),
                display: alias.clone(),
                canonical_value: canonical_id.clone(),
                choices: vec![
                    ArgumentPresentationChoice {
                        label: alias.clone(),
                        value: alias,
                        is_canonical: false,
                    },
                    ArgumentPresentationChoice {
                        label: canonical_id.clone(),
                        value: canonical_id.clone(),
                        is_canonical: true,
                    },
                ],
                unresolved_note: None,
            };
            return Ok(CanonicalizedArgument::scalar(
                Value::from(canonical_id.as_str()),
                slot,
            ));
        }

        match argument {
            CloudTerrastodonAccountArgument::Id(account_id) => {
                let canonical_id = account_id.to_string();
                let slot = PresentedArgumentSlot {
                    path: Vec::new(),
                    display: canonical_id.clone(),
                    canonical_value: canonical_id.clone(),
                    choices: vec![ArgumentPresentationChoice {
                        label: canonical_id.clone(),
                        value: canonical_id.clone(),
                        is_canonical: true,
                    }],
                    unresolved_note: None,
                };
                Ok(CanonicalizedArgument::scalar(
                    Value::from(canonical_id.as_str()),
                    slot,
                ))
            }
            CloudTerrastodonAccountArgument::Alias(alias) => {
                let raw = alias.to_string();
                let slot = PresentedArgumentSlot {
                    path: Vec::new(),
                    display: raw.clone(),
                    canonical_value: raw.clone(),
                    choices: vec![ArgumentPresentationChoice {
                        label: raw.clone(),
                        value: raw.clone(),
                        is_canonical: false,
                    }],
                    unresolved_note: Some(
                        "account alias could not be uniquely resolved from local metadata"
                            .to_owned(),
                    ),
                };
                Ok(CanonicalizedArgument::scalar(
                    Value::from(raw.as_str()),
                    slot,
                ))
            }
        }
    })
}

fn canonicalize_azure_devops_organization_url<'a>(
    url: AzureDevOpsOrganizationUrl,
    _executor: &'a CloudTerrastodonExecutor,
) -> ExecutionFuture<'a, CanonicalizedArgument> {
    Box::pin(async move {
        let (canonical_url, display, choices) = if let Ok(organization_name) =
            url.organization_name()
        {
            let short_name = organization_name.as_ref().to_owned();
            let canonical = format!("https://dev.azure.com/{}", short_name.to_ascii_lowercase());
            let choices = vec![
                ArgumentPresentationChoice {
                    label: short_name.clone(),
                    value: short_name.clone(),
                    is_canonical: false,
                },
                ArgumentPresentationChoice {
                    label: canonical.clone(),
                    value: canonical.clone(),
                    is_canonical: true,
                },
            ];
            (canonical, short_name, choices)
        } else {
            let canonical = url.expanded_form().trim_end_matches('/').to_owned();
            let choices = vec![ArgumentPresentationChoice {
                label: canonical.clone(),
                value: canonical.clone(),
                is_canonical: true,
            }];
            (canonical.clone(), canonical, choices)
        };

        let slot = PresentedArgumentSlot {
            path: Vec::new(),
            display,
            canonical_value: canonical_url.clone(),
            choices,
            unresolved_note: None,
        };
        Ok(CanonicalizedArgument::scalar(
            Value::from(canonical_url.as_str()),
            slot,
        ))
    })
}

crate::register_argument_canonicalizer!(
    CloudTerrastodonAccountArgument,
    canonicalize_account_argument
);

crate::register_argument_canonicalizer!(
    AzureDevOpsOrganizationUrl,
    canonicalize_azure_devops_organization_url
);

#[cfg(test)]
mod tests {
    use super::*;
    use crate::AuthenticationProvider;
    use cloud_terrastodon_auth_types::AuthenticationSelection;
    use cloud_terrastodon_auth_types::Authorization;
    use cloud_terrastodon_auth_types::AzureCredentialResource;
    use cloud_terrastodon_auth_types::CloudTerrastodonAccountCredential;
    use cloud_terrastodon_auth_types::CloudTerrastodonAccountId;
    use cloud_terrastodon_auth_types::CloudTerrastodonAccountProfile;
    use cloud_terrastodon_azure_types::AzureTenantId;
    use cloud_terrastodon_cache::AuthPartition;
    use cloud_terrastodon_cache::WorkCache;
    use std::sync::Arc;
    use teamy_cancellation::CancellationToken;

    #[derive(Debug, Default)]
    struct LocalMetadataOnlyProvider {
        profiles: Vec<CloudTerrastodonAccountProfile>,
    }

    impl AuthenticationProvider for LocalMetadataOnlyProvider {
        fn lookup_account_metadata(
            &self,
            selector: &CloudTerrastodonAccountArgument,
        ) -> Result<Option<CloudTerrastodonAccountProfile>> {
            match selector {
                CloudTerrastodonAccountArgument::Id(id) => Ok(self
                    .profiles
                    .iter()
                    .find(|profile| profile.id == *id)
                    .cloned()),
                CloudTerrastodonAccountArgument::Alias(alias) => {
                    let matches: Vec<_> = self
                        .profiles
                        .iter()
                        .filter(|profile| profile.alias == *alias)
                        .cloned()
                        .collect();
                    if matches.len() == 1 {
                        Ok(matches.into_iter().next())
                    } else {
                        Ok(None)
                    }
                }
            }
        }

        fn admit(&self, _selection: &AuthenticationSelection) -> Result<AuthPartition> {
            panic!("canonicalization must never admit credentials");
        }

        fn authorization<'a>(
            &'a self,
            _selection: &'a AuthenticationSelection,
            _resource: AzureCredentialResource,
            _executor: &'a CloudTerrastodonExecutor,
        ) -> ExecutionFuture<'a, Authorization> {
            panic!("canonicalization must never acquire credentials");
        }
    }

    #[derive(Debug, Clone, Facet)]
    struct NestedCommandFixture {
        account: Option<CloudTerrastodonAccountArgument>,
        orgs: Vec<AzureDevOpsOrganizationUrl>,
        label: String,
    }

    #[tokio::test]
    async fn account_argument_canonicalizes_alias_and_guid_equally() -> Result<()> {
        let tenant_id: AzureTenantId = "10000000-0000-4000-8000-000000000001".parse()?;
        let account_id: CloudTerrastodonAccountId =
            "20000000-0000-4000-8000-000000000002".parse()?;
        let other_account_id: CloudTerrastodonAccountId =
            "30000000-0000-4000-8000-000000000003".parse()?;
        let profile = CloudTerrastodonAccountProfile::new(
            account_id,
            "personal".parse()?,
            CloudTerrastodonAccountCredential::AzureCli { tenant_id },
        );
        let provider = Arc::new(LocalMetadataOnlyProvider {
            profiles: vec![profile],
        });

        CancellationToken::new()
            .with_async_scope(async |scope| {
                let executor =
                    CloudTerrastodonExecutor::new(WorkCache::temporary()?, provider, scope);

                let by_alias: CloudTerrastodonAccountArgument = "personal".parse()?;
                let by_guid = CloudTerrastodonAccountArgument::Id(account_id);
                let by_other_guid = CloudTerrastodonAccountArgument::Id(other_account_id);
                let unresolved_alias: CloudTerrastodonAccountArgument = "unknown-alias".parse()?;

                let alias_result =
                    start_canonicalizing_arguments(Peek::new(&by_alias), &executor).await?;
                let guid_result =
                    start_canonicalizing_arguments(Peek::new(&by_guid), &executor).await?;
                let other_result =
                    start_canonicalizing_arguments(Peek::new(&by_other_guid), &executor).await?;
                let unresolved_result =
                    start_canonicalizing_arguments(Peek::new(&unresolved_alias), &executor).await?;

                assert_eq!(alias_result.canonical, guid_result.canonical);
                assert_ne!(alias_result.canonical, other_result.canonical);
                assert_eq!(
                    alias_result.canonical.as_value(),
                    &Value::from(account_id.to_string().as_str())
                );

                let alias_slot = alias_result
                    .presented
                    .slot(&[])
                    .expect("root account slot should be emitted");
                assert_eq!(alias_slot.display, "personal");
                assert_eq!(alias_slot.canonical_value, account_id.to_string());
                assert_eq!(alias_slot.unresolved_note, None);
                assert_eq!(
                    alias_slot.choices,
                    vec![
                        ArgumentPresentationChoice {
                            label: "personal".to_owned(),
                            value: "personal".to_owned(),
                            is_canonical: false,
                        },
                        ArgumentPresentationChoice {
                            label: account_id.to_string(),
                            value: account_id.to_string(),
                            is_canonical: true,
                        },
                    ]
                );
                assert_eq!(alias_result.presented, guid_result.presented);

                let unresolved_slot = unresolved_result
                    .presented
                    .slot(&[])
                    .expect("unresolved alias should emit a presentation slot");
                assert_eq!(unresolved_slot.display, "unknown-alias");
                assert!(unresolved_slot.unresolved_note.is_some());
                assert_eq!(unresolved_slot.choices.len(), 1);
                assert!(!unresolved_slot.choices[0].is_canonical);

                let other_slot = other_result
                    .presented
                    .slot(&[])
                    .expect("unknown GUID should emit a canonical slot");
                assert_eq!(other_slot.display, other_account_id.to_string());
                assert_eq!(other_slot.unresolved_note, None);
                assert_eq!(other_slot.choices.len(), 1);
                assert!(other_slot.choices[0].is_canonical);

                eyre::Ok(())
            })
            .await
    }

    #[tokio::test]
    async fn azure_devops_organization_url_canonicalizes_cloud_and_server_forms() -> Result<()> {
        let provider = Arc::new(LocalMetadataOnlyProvider::default());
        CancellationToken::new()
            .with_async_scope(async |scope| {
                let executor =
                    CloudTerrastodonExecutor::new(WorkCache::temporary()?, provider, scope);

                let short: AzureDevOpsOrganizationUrl = "Contoso".parse()?;
                let dev_url: AzureDevOpsOrganizationUrl =
                    "https://dev.azure.com/contoso/".parse()?;
                let legacy_url: AzureDevOpsOrganizationUrl =
                    "https://CONTOSO.visualstudio.com".parse()?;
                let server_url: AzureDevOpsOrganizationUrl =
                    "http://Server.Example.Invalid:8080/tfs/My%20Collection/".parse()?;

                let short_res =
                    start_canonicalizing_arguments(Peek::new(&short), &executor).await?;
                let dev_res =
                    start_canonicalizing_arguments(Peek::new(&dev_url), &executor).await?;
                let legacy_res =
                    start_canonicalizing_arguments(Peek::new(&legacy_url), &executor).await?;
                let server_res =
                    start_canonicalizing_arguments(Peek::new(&server_url), &executor).await?;

                assert_eq!(short_res.canonical, dev_res.canonical);
                assert_eq!(dev_res.canonical, legacy_res.canonical);
                assert_ne!(dev_res.canonical, server_res.canonical);
                assert_eq!(
                    dev_res.canonical.as_value(),
                    &Value::from("https://dev.azure.com/contoso")
                );
                assert_eq!(
                    server_res.canonical.as_value(),
                    &Value::from("http://server.example.invalid:8080/tfs/My%20Collection")
                );

                let dev_slot = dev_res
                    .presented
                    .slot(&[])
                    .expect("cloud org should emit slot");
                assert_eq!(dev_slot.display, "contoso");
                assert_eq!(dev_slot.canonical_value, "https://dev.azure.com/contoso");
                assert_eq!(dev_slot.choices.len(), 2);
                assert!(!dev_slot.choices[0].is_canonical);
                assert!(dev_slot.choices[1].is_canonical);

                let server_slot = server_res
                    .presented
                    .slot(&[])
                    .expect("server collection should emit slot");
                assert_eq!(
                    server_slot.display,
                    "http://server.example.invalid:8080/tfs/My%20Collection"
                );
                assert_eq!(server_slot.choices.len(), 1);
                assert!(server_slot.choices[0].is_canonical);

                eyre::Ok(())
            })
            .await
    }

    #[tokio::test]
    async fn walker_handles_nested_structs_options_vecs_and_json_roundtrip() -> Result<()> {
        let tenant_id: AzureTenantId = "10000000-0000-4000-8000-000000000001".parse()?;
        let account_id: CloudTerrastodonAccountId =
            "20000000-0000-4000-8000-000000000002".parse()?;
        let profile = CloudTerrastodonAccountProfile::new(
            account_id,
            "personal".parse()?,
            CloudTerrastodonAccountCredential::AzureCli { tenant_id },
        );
        let provider = Arc::new(LocalMetadataOnlyProvider {
            profiles: vec![profile],
        });

        CancellationToken::new()
            .with_async_scope(async |scope| {
                let executor =
                    CloudTerrastodonExecutor::new(WorkCache::temporary()?, provider, scope);

                let first = NestedCommandFixture {
                    account: Some("personal".parse()?),
                    orgs: vec![
                        "contoso".parse()?,
                        "https://fabrikam.visualstudio.com".parse()?,
                    ],
                    label: "sync".to_owned(),
                };
                let second = NestedCommandFixture {
                    account: Some(CloudTerrastodonAccountArgument::Id(account_id)),
                    orgs: vec![
                        "https://dev.azure.com/CONTOSO".parse()?,
                        "https://dev.azure.com/fabrikam".parse()?,
                    ],
                    label: "sync".to_owned(),
                };
                let without_account = NestedCommandFixture {
                    account: None,
                    orgs: Vec::new(),
                    label: "sync".to_owned(),
                };

                let first_res =
                    start_canonicalizing_arguments(Peek::new(&first), &executor).await?;
                let second_res =
                    start_canonicalizing_arguments(Peek::new(&second), &executor).await?;
                let none_res =
                    start_canonicalizing_arguments(Peek::new(&without_account), &executor).await?;

                assert_eq!(first_res.canonical, second_res.canonical);
                assert_ne!(first_res.canonical, none_res.canonical);

                let json = first_res.canonical.to_json_string()?;
                let decoded = CanonicalOperationArguments::from_json_str(&json)?;
                assert_eq!(decoded, first_res.canonical);

                let account_slot = first_res
                    .presented
                    .slot(&["account"])
                    .expect("nested account slot");
                assert_eq!(account_slot.display, "personal");
                assert_eq!(account_slot.canonical_value, account_id.to_string());

                let org0_slot = first_res
                    .presented
                    .slot(&["orgs", "0"])
                    .expect("first vec org slot");
                assert_eq!(org0_slot.canonical_value, "https://dev.azure.com/contoso");

                let org1_slot = first_res
                    .presented
                    .slot(&["orgs", "1"])
                    .expect("second vec org slot");
                assert_eq!(org1_slot.canonical_value, "https://dev.azure.com/fabrikam");

                assert_eq!(none_res.presented.slot(&["account"]), None);
                assert_eq!(
                    none_res
                        .canonical
                        .as_value()
                        .as_object()
                        .and_then(|object| object.get("account")),
                    Some(&Value::NULL)
                );

                eyre::Ok(())
            })
            .await
    }
}
