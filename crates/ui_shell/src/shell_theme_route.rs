use crate::portal_route::PortalRoute;
use crate::shell_theme_id::ShellThemeId;
use crate::shell_theme_section::ShellThemeSection;

/// Route contract for desktop shell hosts exposing first-class Theme resources.
pub trait ShellThemeRoute: PortalRoute + Send + Sync {
    fn themes_inventory_route() -> Self;
    fn theme_detail_route(id: ShellThemeId, section: ShellThemeSection) -> Self;
}
