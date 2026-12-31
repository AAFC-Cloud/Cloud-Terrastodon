/// Primary visualization mode for the Cost Analysis blade.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Hash)]
pub(crate) enum CostChartKind {
    #[default]
    Area,
    StackedBars,
    Table,
}

impl CostChartKind {
    pub const ALL: [Self; 3] = [Self::Area, Self::StackedBars, Self::Table];

    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Area => "Area",
            Self::StackedBars => "Stacked bars",
            Self::Table => "Table",
        }
    }
}
