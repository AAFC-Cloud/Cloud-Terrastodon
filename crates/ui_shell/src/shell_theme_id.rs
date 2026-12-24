use eyre::Report;
use eyre::Result;
use eyre::ensure;
use facet::Facet;
use std::fmt;
use std::str::FromStr;

/// Validated kebab-case identifier for a built-in or user-created shell theme resource.
///
/// Safe for filenames (`<id>.theme.json`), Omnibar routes, and CLI arguments.
#[derive(Clone, Debug, Eq, Hash, Ord, PartialEq, PartialOrd, Facet)]
#[facet(proxy = String)]
pub struct ShellThemeId(String);

impl ShellThemeId {
    pub const AZURE_LIGHT_SLUG: &'static str = "azure-light";
    pub const AZURE_DARK_SLUG: &'static str = "azure-dark";
    pub const TEAMY_SLATE_SLUG: &'static str = "teamy-slate";
    pub const HIGH_CONTRAST_DARK_SLUG: &'static str = "high-contrast-dark";

    #[must_use]
    pub fn azure_light() -> Self {
        Self(Self::AZURE_LIGHT_SLUG.to_owned())
    }

    #[must_use]
    pub fn azure_dark() -> Self {
        Self(Self::AZURE_DARK_SLUG.to_owned())
    }

    #[must_use]
    pub fn teamy_slate() -> Self {
        Self(Self::TEAMY_SLATE_SLUG.to_owned())
    }

    #[must_use]
    pub fn high_contrast_dark() -> Self {
        Self(Self::HIGH_CONTRAST_DARK_SLUG.to_owned())
    }

    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }

    #[must_use]
    pub fn is_built_in(&self) -> bool {
        matches!(
            self.0.as_str(),
            Self::AZURE_LIGHT_SLUG
                | Self::AZURE_DARK_SLUG
                | Self::TEAMY_SLATE_SLUG
                | Self::HIGH_CONTRAST_DARK_SLUG
        )
    }

    /// Normalize a human-entered theme name into a valid kebab-case theme slug.
    #[must_use]
    pub fn slugify(name: &str) -> Self {
        let mut slug = String::new();
        let mut last_dash = true;
        for ch in name.chars() {
            if ch.is_ascii_alphanumeric() {
                slug.push(ch.to_ascii_lowercase());
                last_dash = false;
            } else if !last_dash && slug.len() < 60 {
                slug.push('-');
                last_dash = true;
            }
            if slug.len() >= 60 {
                break;
            }
        }
        while slug.ends_with('-') {
            slug.pop();
        }
        if slug.is_empty() {
            Self("custom-theme".to_owned())
        } else {
            Self(slug)
        }
    }
}

impl Default for ShellThemeId {
    fn default() -> Self {
        Self::azure_light()
    }
}

impl TryFrom<String> for ShellThemeId {
    type Error = Report;

    fn try_from(raw: String) -> Result<Self> {
        let trimmed = raw.trim();
        ensure!(!trimmed.is_empty(), "Theme id cannot be empty");
        ensure!(
            trimmed.len() <= 64,
            "Theme id must be 64 characters or fewer"
        );
        ensure!(
            !trimmed.starts_with('-') && !trimmed.ends_with('-'),
            "Theme id {trimmed:?} cannot start or end with '-'"
        );
        ensure!(
            trimmed
                .bytes()
                .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-'),
            "Theme id {trimmed:?} must contain only lowercase ASCII letters, digits, and '-'"
        );
        ensure!(
            !trimmed.contains("--"),
            "Theme id {trimmed:?} cannot contain consecutive hyphens"
        );
        Ok(Self(trimmed.to_owned()))
    }
}

impl From<&ShellThemeId> for String {
    fn from(id: &ShellThemeId) -> Self {
        id.0.clone()
    }
}

impl FromStr for ShellThemeId {
    type Err = Report;

    fn from_str(value: &str) -> Result<Self> {
        Self::try_from(value.to_ascii_lowercase())
    }
}

impl fmt::Display for ShellThemeId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn validates_slugs_and_rejects_path_traversal() -> Result<()> {
        let valid: ShellThemeId = "midnight-ocean-2".parse()?;
        assert_eq!(valid.as_str(), "midnight-ocean-2");
        assert!(!valid.is_built_in());
        assert!(ShellThemeId::teamy_slate().is_built_in());

        for invalid in [
            "",
            " ",
            "../evil",
            "-leading",
            "trailing-",
            "a--b",
            "bad/id",
        ] {
            assert!(
                ShellThemeId::try_from(invalid.to_owned()).is_err(),
                "expected {invalid:?} to fail"
            );
        }

        assert_eq!(
            ShellThemeId::slugify("My Cool Theme (v2)!").as_str(),
            "my-cool-theme-v2"
        );
        assert_eq!(ShellThemeId::slugify("   ").as_str(), "custom-theme");

        let json = facet_json::to_string(&valid)?;
        assert_eq!(json, "\"midnight-ocean-2\"");
        let roundtrip: ShellThemeId = facet_json::from_str(&json)?;
        assert_eq!(roundtrip, valid);
        Ok(())
    }
}
