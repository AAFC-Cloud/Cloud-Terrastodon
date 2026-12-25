use crate::win32_window::MIN_WINDOW_INNER_SIZE;
use eframe::egui::ViewportBuilder;
use eyre::Report;
use eyre::Result;
use eyre::ensure;
use eyre::eyre;
use facet::Facet;
use std::fmt;
use std::str::FromStr;

/// Explicit offscreen desktop review size in logical points. A background
/// window is still rendered, so the standard agent window capture works.
#[derive(Clone, Copy, Debug, Facet)]
#[facet(proxy = String)]
pub struct BackgroundWindowSize([u16; 2]);

impl BackgroundWindowSize {
    pub(crate) fn configure(self, builder: ViewportBuilder) -> ViewportBuilder {
        builder
            .with_inner_size(self.0.map(f32::from))
            .with_position([-14000., -14000.])
            .with_active(false)
            .with_taskbar(false)
    }
}

impl FromStr for BackgroundWindowSize {
    type Err = Report;
    fn from_str(value: &str) -> Result<Self> {
        let (w, h) = value
            .split_once(['x', 'X'])
            .ok_or_else(|| eyre!("Expected a window size such as 1280x800"))?;
        let size = [w.parse::<u16>()?, h.parse::<u16>()?];
        ensure!(
            size.iter()
                .zip(MIN_WINDOW_INNER_SIZE)
                .all(|(&n, min)| f32::from(n) >= min),
            "Window size must be at least 320x240"
        );
        Ok(Self(size))
    }
}

impl TryFrom<String> for BackgroundWindowSize {
    type Error = Report;
    fn try_from(value: String) -> Result<Self> {
        value.parse()
    }
}

impl fmt::Display for BackgroundWindowSize {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}x{}", self.0[0], self.0[1])
    }
}

impl From<&BackgroundWindowSize> for String {
    fn from(size: &BackgroundWindowSize) -> String {
        size.to_string()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::win32_window::DEFAULT_WINDOW_INNER_SIZE;
    use crate::win32_window::clear_eframe_persisted_window_geometry;
    #[test]
    fn review_uses_requested_size_without_activating_or_restoring_placement() -> Result<()> {
        let persisted = ViewportBuilder::default()
            .with_position([124., 800.])
            .with_maximized(true);
        let size: BackgroundWindowSize = "950x610".parse()?;
        let view = size.configure(clear_eframe_persisted_window_geometry(
            persisted,
            DEFAULT_WINDOW_INNER_SIZE,
        ));
        assert_eq!(view.inner_size, Some([950., 610.].into()));
        assert_eq!(view.active, Some(false));
        assert!(view.position.unwrap().x < -950.);
        assert_ne!(view.maximized, Some(true));
        assert!("12x600".parse::<BackgroundWindowSize>().is_err());
        Ok(())
    }
}
