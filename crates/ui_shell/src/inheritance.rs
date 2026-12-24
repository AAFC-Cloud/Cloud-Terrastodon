use facet::Facet;

/// Declarative override value that either inherits from an enclosing scope or
/// supplies an explicit local override.
///
/// Cascading across `Global -> Window -> Split/Tab` uses [`Self::resolve`] or
/// [`Self::resolve_cascade`].
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Facet)]
#[repr(u8)]
pub enum Inheritance<T> {
    #[default]
    Inherit,
    Override(T),
}

impl<T> Inheritance<T> {
    /// Resolve this layer against a parent value by reference.
    #[must_use]
    pub fn resolve_ref<'a>(&'a self, parent: &'a T) -> &'a T {
        match self {
            Self::Inherit => parent,
            Self::Override(value) => value,
        }
    }

    /// Return the explicit override if one is set.
    #[must_use]
    pub const fn override_value(&self) -> Option<&T> {
        match self {
            Self::Inherit => None,
            Self::Override(value) => Some(value),
        }
    }

    /// Whether this scope overrides its parent instead of inheriting.
    #[must_use]
    pub const fn is_override(&self) -> bool {
        matches!(self, Self::Override(_))
    }
}

impl<T: Copy> Inheritance<T> {
    /// Resolve this layer against a parent value.
    #[must_use]
    pub const fn resolve(self, parent: T) -> T {
        match self {
            Self::Inherit => parent,
            Self::Override(value) => value,
        }
    }

    /// Resolve a three-level `Global -> Window -> Split/Tab` cascade.
    #[must_use]
    pub const fn resolve_cascade(global: T, window: Self, scope: Self) -> T {
        scope.resolve(window.resolve(global))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cascades_across_global_window_and_tab_scopes() {
        assert_eq!(
            Inheritance::resolve_cascade(10_u32, Inheritance::Inherit, Inheritance::Inherit),
            10
        );
        assert_eq!(
            Inheritance::resolve_cascade(10_u32, Inheritance::Override(20), Inheritance::Inherit),
            20
        );
        assert_eq!(
            Inheritance::resolve_cascade(10_u32, Inheritance::Inherit, Inheritance::Override(30)),
            30
        );
        assert_eq!(
            Inheritance::resolve_cascade(
                10_u32,
                Inheritance::Override(20),
                Inheritance::Override(30)
            ),
            30
        );
    }

    #[test]
    fn facet_json_roundtrip_preserves_inherit_and_override() -> eyre::Result<()> {
        for value in [Inheritance::Inherit, Inheritance::Override(42_u32)] {
            let encoded = facet_json::to_string(&value)?;
            let decoded: Inheritance<u32> = facet_json::from_str(&encoded)?;
            assert_eq!(decoded, value);
        }
        Ok(())
    }
}
