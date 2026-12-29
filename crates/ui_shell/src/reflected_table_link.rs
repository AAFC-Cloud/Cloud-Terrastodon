use crate::default_reflected_table_semantics::DefaultReflectedTableSemantics;
use crate::portal_route::PortalRoute;
use crate::reflected_table_semantics::ReflectedTableSemantics;
use crate::shell_navigation_drag::ShellNavigationDrag;
use crate::shell_tab_open::ShellTabOpen;
use eframe::egui::Response;

/// Link activation and drag contract for a [`crate::reflected_table::ReflectedTable`].
pub trait ReflectedTableLink: Sized {
    /// Default value formatting and navigation semantics for tables producing this link type.
    type DefaultSemantics: ReflectedTableSemantics<Self> + Default;

    /// Interpret a link click, background-open gesture, or drag registration.
    fn from_link_response(
        response: &Response,
        build: impl FnOnce() -> Option<Self>,
    ) -> Option<Self>;

    /// A linked cell can display a different field from the navigation key.
    fn from_cell_response(
        response: &Response,
        _field: &str,
        _text: &str,
        build: impl FnOnce() -> Option<Self>,
    ) -> Option<Self> {
        Self::from_link_response(response, build)
    }
}

impl ReflectedTableLink for () {
    type DefaultSemantics = DefaultReflectedTableSemantics;

    fn from_link_response(
        _response: &Response,
        _build: impl FnOnce() -> Option<Self>,
    ) -> Option<Self> {
        None
    }
}

impl<R> ReflectedTableLink for ShellTabOpen<R>
where
    R: PortalRoute + Send + Sync,
{
    type DefaultSemantics = DefaultReflectedTableSemantics;

    fn from_link_response(
        response: &Response,
        build: impl FnOnce() -> Option<Self>,
    ) -> Option<Self> {
        if Self::opens_in_background(response) {
            build().map(Self::in_background)
        } else if response.clicked() {
            build()
        } else {
            ShellNavigationDrag::register(response, || build().map(Self::into_target), |_| {});
            None
        }
    }
}
