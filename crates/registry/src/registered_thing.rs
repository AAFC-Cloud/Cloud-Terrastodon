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
crate::register_thing!(String);
crate::register_thing!(std::path::PathBuf);
