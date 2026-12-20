//! Inline SVG icon set. Icons are embedded as raw bytes and exposed through
//! the app's `AssetSource`, then painted as `svg().path(..)` elements tinted
//! by the element's text colour. Paint-time asset data is cached by path, so
//! no bytes are hashed or copied per frame. Paths are drawn for a 24×24
//! viewBox with a 1.8-weight stroke at the normal icon size.

use std::borrow::Cow;

use gpui::*;

macro_rules! icon_data {
    ($name:ident, $file:expr) => {
        const $name: &[u8] = include_bytes!(concat!("../../../assets/icons/", $file));
    };
}

icon_data!(BOOK, "book.svg");
icon_data!(GRID, "grid.svg");
icon_data!(LIST, "list.svg");
icon_data!(FILE_TEXT, "file-text.svg");
icon_data!(PAGE, "page.svg");
icon_data!(ZOOM, "zoom.svg");
icon_data!(SEARCH, "search.svg");
icon_data!(BOOKMARK, "bookmark.svg");
icon_data!(HIGHLIGHTER, "highlighter.svg");
icon_data!(CHEVRON_LEFT, "chevron-left.svg");
icon_data!(CHEVRON_RIGHT, "chevron-right.svg");
icon_data!(CHEVRON_FIRST, "chevron-first.svg");
icon_data!(CHEVRON_LAST, "chevron-last.svg");
icon_data!(CHEVRON_DOWN, "chevron-down.svg");
icon_data!(MINUS, "minus.svg");
icon_data!(PLUS, "plus.svg");
icon_data!(FIT_WIDTH, "fit-width.svg");
icon_data!(FIT_PAGE, "fit-page.svg");
icon_data!(FOCUS, "focus.svg");
icon_data!(FULLSCREEN, "fullscreen.svg");
icon_data!(MORE, "more.svg");
icon_data!(X, "x.svg");
icon_data!(MINUS_WINDOW, "minus-window.svg");
icon_data!(SQUARE, "square.svg");
icon_data!(RESTORE, "restore.svg");
icon_data!(FOLDER_OPEN, "folder-open.svg");

/// One of the built-in chrome icons.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Icon {
    Book,
    Grid,
    List,
    FileText,
    Page,
    Zoom,
    Search,
    Bookmark,
    Highlighter,
    ChevronLeft,
    ChevronRight,
    ChevronFirst,
    ChevronLast,
    ChevronDown,
    Minus,
    Plus,
    FitWidth,
    FitPage,
    Focus,
    Fullscreen,
    More,
    Close,
    Minimize,
    Maximize,
    Restore,
    FolderOpen,
}

const ICONS: [(&str, &[u8]); 26] = [
    ("icons/book.svg", BOOK),
    ("icons/grid.svg", GRID),
    ("icons/list.svg", LIST),
    ("icons/file-text.svg", FILE_TEXT),
    ("icons/page.svg", PAGE),
    ("icons/zoom.svg", ZOOM),
    ("icons/search.svg", SEARCH),
    ("icons/bookmark.svg", BOOKMARK),
    ("icons/highlighter.svg", HIGHLIGHTER),
    ("icons/chevron-left.svg", CHEVRON_LEFT),
    ("icons/chevron-right.svg", CHEVRON_RIGHT),
    ("icons/chevron-first.svg", CHEVRON_FIRST),
    ("icons/chevron-last.svg", CHEVRON_LAST),
    ("icons/chevron-down.svg", CHEVRON_DOWN),
    ("icons/minus.svg", MINUS),
    ("icons/plus.svg", PLUS),
    ("icons/fit-width.svg", FIT_WIDTH),
    ("icons/fit-page.svg", FIT_PAGE),
    ("icons/focus.svg", FOCUS),
    ("icons/fullscreen.svg", FULLSCREEN),
    ("icons/more.svg", MORE),
    ("icons/x.svg", X),
    ("icons/minus-window.svg", MINUS_WINDOW),
    ("icons/square.svg", SQUARE),
    ("icons/restore.svg", RESTORE),
    ("icons/folder-open.svg", FOLDER_OPEN),
];

/// Bundled asset source for the chrome icons.
pub(crate) struct RpdfAssets;

impl AssetSource for RpdfAssets {
    fn load(&self, path: &str) -> Result<Option<Cow<'static, [u8]>>> {
        Ok(ICONS
            .iter()
            .find(|(name, _)| *name == path)
            .map(|(_, bytes)| Cow::Borrowed(*bytes)))
    }

    fn list(&self, path: &str) -> Result<Vec<SharedString>> {
        if path == "icons" || path == "icons/" {
            return Ok(ICONS
                .iter()
                .filter_map(|(name, _)| name.strip_prefix("icons/").map(SharedString::from))
                .collect());
        }
        Ok(Vec::new())
    }
}

impl Icon {
    fn path(self) -> SharedString {
        // Static names avoid per-frame heap allocation even for names longer
        // than the inline `SmolStr` capacity.
        match self {
            Self::Book => SharedString::new_static("icons/book.svg"),
            Self::Grid => SharedString::new_static("icons/grid.svg"),
            Self::List => SharedString::new_static("icons/list.svg"),
            Self::FileText => SharedString::new_static("icons/file-text.svg"),
            Self::Page => SharedString::new_static("icons/page.svg"),
            Self::Zoom => SharedString::new_static("icons/zoom.svg"),
            Self::Search => SharedString::new_static("icons/search.svg"),
            Self::Bookmark => SharedString::new_static("icons/bookmark.svg"),
            Self::Highlighter => SharedString::new_static("icons/highlighter.svg"),
            Self::ChevronLeft => SharedString::new_static("icons/chevron-left.svg"),
            Self::ChevronRight => SharedString::new_static("icons/chevron-right.svg"),
            Self::ChevronFirst => SharedString::new_static("icons/chevron-first.svg"),
            Self::ChevronLast => SharedString::new_static("icons/chevron-last.svg"),
            Self::ChevronDown => SharedString::new_static("icons/chevron-down.svg"),
            Self::Minus => SharedString::new_static("icons/minus.svg"),
            Self::Plus => SharedString::new_static("icons/plus.svg"),
            Self::FitWidth => SharedString::new_static("icons/fit-width.svg"),
            Self::FitPage => SharedString::new_static("icons/fit-page.svg"),
            Self::Focus => SharedString::new_static("icons/focus.svg"),
            Self::Fullscreen => SharedString::new_static("icons/fullscreen.svg"),
            Self::More => SharedString::new_static("icons/more.svg"),
            Self::Close => SharedString::new_static("icons/x.svg"),
            Self::Minimize => SharedString::new_static("icons/minus-window.svg"),
            Self::Maximize => SharedString::new_static("icons/square.svg"),
            Self::Restore => SharedString::new_static("icons/restore.svg"),
            Self::FolderOpen => SharedString::new_static("icons/folder-open.svg"),
        }
    }

    /// Paint the icon at `size` CSS pixels in `color`.
    pub fn element(self, size: f32, color: Rgba) -> AnyElement {
        svg()
            .path(self.path())
            .size(px(size))
            .flex_none()
            .text_color(color)
            .into_any_element()
    }
}
