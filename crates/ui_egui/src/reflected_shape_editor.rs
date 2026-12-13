use eframe::egui::Ui;
use eyre::Result;
use facet::Shape;
use facet::Variant;
use facet_reflect::Poke;

pub(crate) type ReflectedCustomEditorFn<'a> =
    Box<dyn FnMut(&mut Ui, Poke<'_, 'static>) -> bool + 'a>;
pub(crate) type ReflectedVariantPredicateFn<'a> = Box<dyn Fn(usize, &'static Variant) -> bool + 'a>;
pub(crate) type ReflectedVariantLabelFn<'a> = Box<dyn Fn(usize, &'static Variant) -> String + 'a>;

/// A shape-keyed editor hook used by [`crate::reflected_value_editor::ReflectedValueEditor`].
///
/// Mirrors [`crate::reflected_shape_renderer::ReflectedShapeRenderer`] for
/// mutable Facet forms: custom domain widgets (such as sliders or policy-bound
/// read-only fields) and safe enum variant switchers register by [`Shape`].
pub(crate) enum ReflectedShapeEditor<'a> {
    /// Custom inline control rendered in the value column for a matching [`Shape`].
    Custom {
        shape: &'static Shape,
        show: ReflectedCustomEditorFn<'a>,
    },
    /// Safe enum variant selector powered by `facet_reflect::Partial`.
    ///
    /// After rendering the variant dropdown and switching variants on selection,
    /// `ReflectedValueEditor` recurses into the active variant's fields so
    /// invalid variant/field combinations remain unrepresentable.
    Enum {
        shape: &'static Shape,
        switch_variant: fn(&mut Poke<'_, 'static>, usize) -> Result<()>,
        is_visible: Option<ReflectedVariantPredicateFn<'a>>,
        is_enabled: Option<ReflectedVariantPredicateFn<'a>>,
        label: Option<ReflectedVariantLabelFn<'a>>,
    },
}

impl ReflectedShapeEditor<'_> {
    pub(crate) const fn shape(&self) -> &'static Shape {
        match self {
            Self::Custom { shape, .. } | Self::Enum { shape, .. } => shape,
        }
    }
}
