use crate::portal_tab_open::PortalTabOpen;
use crate::reflected_value::ReflectedValue;
use eframe::egui::ImageSource;
use eframe::egui::Ui;
use egui_extras::Column;
use facet::Field;
use std::borrow::Cow;

/// The display and navigation fields for a visible Facet table column.
pub(crate) struct ReflectedTableColumn {
    pub label: Cow<'static, str>,
    pub render_cell: Option<fn(&mut Ui, ReflectedValue<'_>)>,
    pub header_hint: Option<&'static str>,
    pub field: &'static str,
    pub link_field: Option<&'static str>,
    pub identifier_field: Option<&'static str>,
    pub activates_row: bool,
    pub secondary_text: Option<&'static str>,
    pub can_group: bool,
    navigation: Option<fn(ReflectedValue<'_>) -> Option<PortalTabOpen>>,
    icon: Option<fn(&Ui, ReflectedValue<'_>) -> Option<ImageSource<'static>>>,
    width: Option<f32>,
}

impl ReflectedTableColumn {
    pub const fn new(label: &'static str, field: &'static str) -> Self {
        Self {
            label: Cow::Borrowed(label),
            render_cell: None,
            header_hint: None,
            field,
            link_field: None,
            identifier_field: None,
            activates_row: false,
            secondary_text: None,
            can_group: false,
            navigation: None,
            icon: None,
            width: None,
        }
    }

    /// Show a record field under its reflected wire name.
    pub fn from_field(field: &Field) -> Self {
        let mut column = Self::new(field.name, field.name).groupable();
        let name = field.effective_name();
        let mut text = name.chars();
        if let Some(first) = text.next() {
            column.label = Cow::Owned(
                first
                    .to_uppercase()
                    .chain(text.map(|character| if character == '_' { ' ' } else { character }))
                    .collect(),
            );
        }
        column
    }

    /// Customize the cell while keeping the underlying field for search and sort.
    pub const fn with_cell_renderer(mut self, render: fn(&mut Ui, ReflectedValue<'_>)) -> Self {
        self.render_cell = Some(render);
        self
    }

    pub const fn with_header_hint(mut self, hint: &'static str) -> Self {
        self.header_hint = Some(hint);
        self
    }

    pub const fn with_width(mut self, width: f32) -> Self {
        self.width = Some(width);
        self
    }

    pub const fn with_link(mut self, field: &'static str) -> Self {
        self.link_field = Some(field);
        self
    }

    /// Resolve links from the complete row when the displayed cell is a wire value.
    pub const fn with_navigation(
        mut self,
        navigation: fn(ReflectedValue<'_>) -> Option<PortalTabOpen>,
    ) -> Self {
        self.navigation = Some(navigation);
        self
    }

    pub fn navigation_open(&self, row: ReflectedValue<'_>) -> Option<PortalTabOpen> {
        if let Some(navigation) = self.navigation {
            return navigation(row);
        }
        row.column(self.link_field.unwrap_or(self.field))?
            .navigation_target()
            .map(PortalTabOpen::Current)
    }

    /// Show and copy a separate identifier without changing cell navigation.
    pub const fn with_identifier(mut self, field: &'static str) -> Self {
        self.identifier_field = Some(field);
        self
    }

    /// Activate the row through its destination or the caller's local UI
    /// action. Keep Ctrl-click available for row selection in either case.
    pub const fn with_row_link(mut self) -> Self {
        self.activates_row = true;
        self
    }

    pub const fn with_icon(
        mut self,
        icon: fn(&Ui, ReflectedValue<'_>) -> Option<ImageSource<'static>>,
    ) -> Self {
        self.icon = Some(icon);
        self
    }

    pub const fn with_secondary_text(mut self, field: &'static str) -> Self {
        self.secondary_text = Some(field);
        self
    }

    /// Offer this field in the table's Group by menu.
    /// A separate identifier or linked field supplies the distinct group identity.
    pub const fn groupable(mut self) -> Self {
        self.can_group = true;
        self
    }

    pub fn icon(&self, ui: &Ui, row: ReflectedValue<'_>) -> Option<ImageSource<'static>> {
        self.icon?(ui, row)
    }

    pub fn layout(&self) -> Column {
        self.width
            .map_or_else(Column::remainder, Column::initial)
            .at_least(96.0)
            .clip(true)
    }

    pub fn initial_width(&self) -> f32 {
        self.width.unwrap_or(170.0)
    }
}
