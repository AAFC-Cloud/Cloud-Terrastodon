use arbitrary::Arbitrary;
use arbitrary::Unstructured;
use facet::Facet;
use facet_value::Value;
use jiff::Timestamp;
use jiff::ZonedDateTime;
use jiff::tz::TimeZone;
use std::any::Any;
use std::any::type_name;
use std::borrow::Cow;
use std::collections::BTreeMap;
use std::collections::BTreeSet;
use std::collections::HashMap;
use std::collections::HashSet;
use std::sync::Arc;

/// Compile-time proof that a type is registered as a [`crate::Thing`].
///
/// Generated automatically by [`crate::register_thing!`] beside the defining type
/// so trait contracts (`register_arbitrary!`, `register_operation!`, CLI mounts,
/// pipeline planners, etc.) fail at compile time when `register_thing!` is missing:
///
/// ```compile_fail,E0277
/// use arbitrary::Arbitrary;
/// use facet::Facet;
///
/// #[derive(Facet, Arbitrary)]
/// struct MissingThing(u8);
///
/// cloud_terrastodon_registry::register_arbitrary!(MissingThing);
/// ```
#[diagnostic::on_unimplemented(
    message = "`{Self}` must be registered with `register_thing!` before attaching registry contracts",
    label = "missing `cloud_terrastodon_registry::register_thing!({Self});`",
    note = "register the type once beside its definition with `register_thing!` rather than duplicating Thing registration inside trait macros"
)]
pub trait RegisteredThing {}

impl<T: RegisteredThing> RegisteredThing for Vec<T> {}
impl<T: RegisteredThing> RegisteredThing for Arc<T> {}
impl<T: RegisteredThing> RegisteredThing for Box<T> {}
impl<T: RegisteredThing> RegisteredThing for Option<T> {}
impl<T: RegisteredThing + Clone> RegisteredThing for Cow<'_, T> {}
impl<K: RegisteredThing, V: RegisteredThing> RegisteredThing for HashMap<K, V> {}
impl<K: RegisteredThing, V: RegisteredThing> RegisteredThing for BTreeMap<K, V> {}
impl<T: RegisteredThing> RegisteredThing for HashSet<T> {}
impl<T: RegisteredThing> RegisteredThing for BTreeSet<T> {}
impl<A: RegisteredThing, B: RegisteredThing> RegisteredThing for (A, B) {}

crate::register_thing!(());
// The notebook codec and projections require concrete, shared constructors.
// Reaching a scalar through an unrelated field only supplies its name.
crate::register_thing!(bool);
crate::register_thing!(String);
crate::register_thing!(i8);
crate::register_thing!(i16);
crate::register_thing!(i32);
crate::register_thing!(i64);
crate::register_thing!(isize);
crate::register_thing!(u8);
crate::register_thing!(u16);
crate::register_thing!(u32);
crate::register_thing!(u64);
crate::register_thing!(usize);
crate::register_thing!(f32);
crate::register_thing!(f64);
crate::register_thing!(Value);
crate::register_thing!(Result<Value, String>);
crate::register_thing!(std::path::PathBuf);

impl RegisteredThing for ZonedDateTime {}
crate::register_thing!(exact ZonedDateTime);

fn invoke_arbitrary_zoned_date_time(
    input: &mut (dyn Any + Send),
) -> eyre::Result<Box<dyn Any + Send>> {
    let bytes = input
        .downcast_mut::<crate::ArbitraryBytes>()
        .ok_or_else(|| {
            eyre::eyre!(
                "mutable invocation expected input type {}, but received a different erased value",
                type_name::<crate::ArbitraryBytes>()
            )
        })?;
    let mut unstructured = Unstructured::new(bytes.as_slice());
    let timestamp = Timestamp::arbitrary(&mut unstructured)?;
    let time_zone = TimeZone::arbitrary(&mut unstructured)?;
    bytes.replace_remaining(unstructured.take_rest().to_vec());
    Ok(Box::new(ZonedDateTime::new(timestamp, time_zone)) as Box<dyn Any + Send>)
}

static ZONED_DATE_TIME_ARBITRARY: crate::ArbitraryRegistration = crate::ArbitraryRegistration::new(
    ZonedDateTime::SHAPE,
    invoke_arbitrary_zoned_date_time,
    crate::runtime_from_boxed::<ZonedDateTime>,
    crate::RegistrationSite::new(file!(), line!()),
);

#[crate::distributed_slice(crate::CONTRACT_REGISTRATION_POINTS)]
static ZONED_DATE_TIME_ARBITRARY_CONTRACT: crate::ContractRegistration =
    crate::ContractRegistration::of::<ZonedDateTime, crate::ArbitraryRegistration>(
        &ZONED_DATE_TIME_ARBITRARY,
        crate::RegistrationSite::new(file!(), line!()),
    );
