use facet::Facet;

/// Shape and corner-radius settings carried by a shell theme resource.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Facet)]
pub struct ShellThemeGeometry {
    #[facet(default = 6)]
    pub widget_corner_radius: u8,
    #[facet(default = 8)]
    pub window_corner_radius: u8,
    #[facet(default = true)]
    pub omnibar_pill: bool,
}

impl Default for ShellThemeGeometry {
    fn default() -> Self {
        Self {
            widget_corner_radius: 6,
            window_corner_radius: 8,
            omnibar_pill: true,
        }
    }
}

impl ShellThemeGeometry {
    #[must_use]
    pub const fn teamy_slate() -> Self {
        Self {
            widget_corner_radius: 6,
            window_corner_radius: 10,
            omnibar_pill: true,
        }
    }

    #[must_use]
    pub const fn high_contrast() -> Self {
        Self {
            widget_corner_radius: 2,
            window_corner_radius: 4,
            omnibar_pill: true,
        }
    }
}
