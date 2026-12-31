/// Placement for the direct destinations of one favorites folder.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum FavoriteOpenMode {
    Background,
    Group,
    Window,
}
