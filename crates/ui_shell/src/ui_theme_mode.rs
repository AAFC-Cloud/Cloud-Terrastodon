use crate::shell_strings::ShellStrings;
use eframe::egui::Visuals;
use facet::Facet;
use std::fmt;
use std::str::FromStr;

/// Global or per-window theme mode for a desktop egui shell interface.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Facet)]
#[repr(u8)]
pub enum UiThemeMode {
    #[default]
    Light,
    Dark,
    System,
}

impl UiThemeMode {
    pub const ALL: [Self; 3] = [Self::Light, Self::Dark, Self::System];

    #[must_use]
    pub const fn key(self) -> &'static str {
        match self {
            Self::Light => "light",
            Self::Dark => "dark",
            Self::System => "system",
        }
    }

    #[must_use]
    pub fn label(self, strings: &(impl AsRef<ShellStrings> + ?Sized)) -> &'static str {
        let shell = strings.as_ref();
        match self {
            Self::Light => shell.theme_light,
            Self::Dark => shell.theme_dark,
            Self::System => shell.theme_system,
        }
    }

    #[must_use]
    pub const fn is_dark(self, system_dark: bool) -> bool {
        match self {
            Self::Light => false,
            Self::Dark => true,
            Self::System => system_dark,
        }
    }

    #[must_use]
    pub fn visuals(self, system_dark: bool) -> Visuals {
        if self.is_dark(system_dark) {
            Visuals::dark()
        } else {
            Visuals::light()
        }
    }
}

impl fmt::Display for UiThemeMode {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.key())
    }
}

impl FromStr for UiThemeMode {
    type Err = eyre::Report;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        match value.trim().to_ascii_lowercase().as_str() {
            "light" => Ok(Self::Light),
            "dark" => Ok(Self::Dark),
            "system" | "auto" => Ok(Self::System),
            other => Err(eyre::eyre!(
                "Unknown theme {other:?}; expected light, dark, or system"
            )),
        }
    }
}
