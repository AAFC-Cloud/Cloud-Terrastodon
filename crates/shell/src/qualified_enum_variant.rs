use cloud_terrastodon_registry::RegisteredShape;
use eyre::Result;
use eyre::ensure;
use eyre::eyre;
use facet::Type;
use facet::UserType;
use facet_reflect::Peek;

/// A qualified enum literal carries the actual registered shape identity, not a JSON string.
pub(crate) struct QualifiedEnumVariant {
    shape: RegisteredShape,
    name: &'static str,
}

impl QualifiedEnumVariant {
    pub(crate) fn parse(source: &str) -> Result<Option<Self>> {
        // A quoted JSON literal containing `::` remains a JSON literal.
        if !source.starts_with(char::is_alphabetic) {
            return Ok(None);
        }
        let Some((qualifier, name)) = source.rsplit_once("::") else {
            return Ok(None);
        };
        let shape: RegisteredShape = qualifier.parse()?;
        let Type::User(UserType::Enum(enumeration)) = shape.shape().ty else {
            return Err(eyre!("Expected a registered enum type, got {qualifier}"));
        };
        ensure!(
            !shape.shape().has_any_proxy(),
            "Enum literal cannot use a proxy type"
        );
        let variant = enumeration
            .variants
            .iter()
            .find(|variant| {
                variant.name.eq_ignore_ascii_case(name)
                    || variant.effective_name().eq_ignore_ascii_case(name)
            })
            .ok_or_else(|| eyre!("Unknown variant {source:?}"))?;
        Ok(Some(Self {
            shape,
            name: variant.name,
        }))
    }

    pub(crate) fn matches(&self, actual: Peek<'_, 'static>) -> Result<bool> {
        let actual = actual.innermost_peek();
        // In particular, `is not` must not authorize on a wrong/missing type,
        // nor should a JSON string with the same spelling impersonate an enum.
        ensure!(
            actual.shape().is_shape(self.shape.shape()),
            "Enum operand type mismatch: expected {}, got {}",
            self.shape,
            actual.shape()
        );
        let enumeration = actual.into_enum()?;
        Ok(enumeration.active_variant()?.name == self.name)
    }
}
