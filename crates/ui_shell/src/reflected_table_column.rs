use crate::reflected_table_link::ReflectedTableLink;
use crate::reflected_table_semantics::ReflectedTableSemantics;
use crate::reflected_value::ReflectedValue;
use crate::reflected_value_presentation::ReflectedValuePresentation;
use crate::shell_icon::ShellIcon;
use eframe::egui::ImageSource;
use eframe::egui::Ui;
use egui_extras::Column;
use facet::Field;
use std::borrow::Cow;

/// The display and navigation fields for a visible Facet table column.
pub struct ReflectedTableColumn<O = ()> {
    pub label: Cow<'static, str>,
    pub render_cell: Option<fn(&mut Ui, ReflectedValue<'_>)>,
    pub header_hint: Option<&'static str>,
    pub field: Cow<'static, str>,
    pub key: Option<&'static str>,
    pub default_visible: bool,
    pub default_presentation: ReflectedValuePresentation,
    pub link_field: Option<&'static str>,
    pub identifier_field: Option<&'static str>,
    pub activates_row: bool,
    pub secondary_text: Option<&'static str>,
    pub can_group: bool,
    navigation: Option<fn(ReflectedValue<'_>) -> Option<O>>,
    icon: Option<fn(&Ui, ReflectedValue<'_>) -> Option<ImageSource<'static>>>,
    shell_icon: Option<fn(&Ui, ReflectedValue<'_>) -> Option<ShellIcon>>,
    width: Option<f32>,
}

impl<O> ReflectedTableColumn<O> {
    #[must_use]
    pub const fn new(label: &'static str, field: &'static str) -> Self {
        Self {
            label: Cow::Borrowed(label),
            render_cell: None,
            header_hint: None,
            field: Cow::Borrowed(field),
            key: None,
            default_visible: true,
            default_presentation: ReflectedValuePresentation::Auto,
            link_field: None,
            identifier_field: None,
            activates_row: false,
            secondary_text: None,
            can_group: false,
            navigation: None,
            icon: None,
            shell_icon: None,
            width: None,
        }
    }

    /// Construct a column backed by a runtime field path (for example, a projected field
    /// or dynamic JSON object key).
    #[must_use]
    pub fn dynamic(
        label: impl Into<Cow<'static, str>>,
        field: impl Into<Cow<'static, str>>,
    ) -> Self {
        Self {
            label: label.into(),
            render_cell: None,
            header_hint: None,
            field: field.into(),
            key: None,
            default_visible: true,
            default_presentation: ReflectedValuePresentation::Auto,
            link_field: None,
            identifier_field: None,
            activates_row: false,
            secondary_text: None,
            can_group: false,
            navigation: None,
            icon: None,
            shell_icon: None,
            width: None,
        }
    }

    /// Construct a groupable column from a runtime field or dynamic object key name.
    #[must_use]
    pub fn from_dynamic_field(field: impl Into<Cow<'static, str>>) -> Self {
        let field = field.into();
        let label = Cow::Owned(humanize_field_label(field.as_ref()));
        Self::dynamic(label, field).groupable()
    }

    /// Stable persistence key for this column, defaulting to `field`.
    #[must_use]
    pub fn key(&self) -> &str {
        self.key.unwrap_or(self.field.as_ref())
    }

    /// Assign an explicit persistence key when multiple columns project the same reflected field
    /// (for example, showing a timestamp column as both a relative delta and a local datetime).
    #[must_use]
    pub const fn with_key(mut self, key: &'static str) -> Self {
        self.key = Some(key);
        self
    }

    /// Start this column hidden until the user enables it in the `Columns` popover.
    #[must_use]
    pub const fn hidden_by_default(mut self) -> Self {
        self.default_visible = false;
        self
    }

    /// Declare the default cell presentation when the user leaves this column on `Auto`.
    #[must_use]
    pub fn with_presentation(mut self, presentation: ReflectedValuePresentation) -> Self {
        self.default_presentation = presentation;
        self
    }

    /// Show a record field under its reflected wire name.
    #[must_use]
    pub fn from_field(field: &Field) -> Self {
        let mut column = Self::new(field.name, field.name).groupable();
        column.label = Cow::Owned(humanize_field_label(field.effective_name()));
        column
    }

    /// Customize the cell while keeping the underlying field for search and sort.
    #[must_use]
    pub const fn with_cell_renderer(mut self, render: fn(&mut Ui, ReflectedValue<'_>)) -> Self {
        self.render_cell = Some(render);
        self
    }

    #[must_use]
    pub const fn with_header_hint(mut self, hint: &'static str) -> Self {
        self.header_hint = Some(hint);
        self
    }

    #[must_use]
    pub const fn with_width(mut self, width: f32) -> Self {
        self.width = Some(width);
        self
    }

    #[must_use]
    pub const fn with_link(mut self, field: &'static str) -> Self {
        self.link_field = Some(field);
        self
    }

    /// Resolve links from the complete row when the displayed cell is a wire value.
    #[must_use]
    pub const fn with_navigation(
        mut self,
        navigation: fn(ReflectedValue<'_>) -> Option<O>,
    ) -> Self {
        self.navigation = Some(navigation);
        self
    }

    #[must_use]
    pub fn navigation_open_with<S>(&self, row: ReflectedValue<'_>, semantics: &S) -> Option<O>
    where
        O: ReflectedTableLink,
        S: ReflectedTableSemantics<O>,
    {
        if let Some(navigation) = self.navigation {
            return navigation(row);
        }
        row.column(self.link_field.unwrap_or(self.field.as_ref()))
            .and_then(|value| semantics.default_navigation(value))
    }

    /// Show and copy a separate identifier without changing cell navigation.
    #[must_use]
    pub const fn with_identifier(mut self, field: &'static str) -> Self {
        self.identifier_field = Some(field);
        self
    }

    /// Activate the row through its destination or the caller's local UI
    /// action. Keep Ctrl-click available for row selection in either case.
    #[must_use]
    pub const fn with_row_link(mut self) -> Self {
        self.activates_row = true;
        self
    }

    #[must_use]
    pub const fn with_icon(
        mut self,
        icon: fn(&Ui, ReflectedValue<'_>) -> Option<ImageSource<'static>>,
    ) -> Self {
        self.icon = Some(icon);
        self
    }

    /// Attach a vector, glyph, or image icon to each rendered cell.
    #[must_use]
    pub const fn with_shell_icon(
        mut self,
        icon: fn(&Ui, ReflectedValue<'_>) -> Option<ShellIcon>,
    ) -> Self {
        self.shell_icon = Some(icon);
        self
    }

    #[must_use]
    pub const fn with_secondary_text(mut self, field: &'static str) -> Self {
        self.secondary_text = Some(field);
        self
    }

    /// Offer this field in the table's Group by menu.
    /// A separate identifier or linked field supplies the distinct group identity.
    #[must_use]
    pub const fn groupable(mut self) -> Self {
        self.can_group = true;
        self
    }

    #[must_use]
    pub fn icon(&self, ui: &Ui, row: ReflectedValue<'_>) -> Option<ShellIcon> {
        if let Some(icon) = self.shell_icon {
            return icon(ui, row);
        }
        self.icon
            .and_then(|icon| icon(ui, row))
            .map(ShellIcon::Image)
    }

    #[must_use]
    pub fn layout(&self) -> Column {
        self.width
            .map_or_else(Column::remainder, Column::initial)
            .clip(true)
    }

    #[must_use]
    pub const fn has_explicit_width(&self) -> bool {
        self.width.is_some()
    }

    #[must_use]
    pub fn initial_width(&self) -> f32 {
        self.width.unwrap_or(170.0)
    }
}

fn humanize_field_label(name: &str) -> String {
    let mut text = name.chars();
    let Some(first) = text.next() else {
        return String::new();
    };
    first
        .to_uppercase()
        .chain(text.map(|character| if character == '_' { ' ' } else { character }))
        .collect()
}
