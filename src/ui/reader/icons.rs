//! Inline SVG icon set. Icons are embedded as raw bytes and painted through
//! GPUI's `svg().data(..)` path, tinted by the element's text colour, so no
//! asset source needs to be registered with the application. Paths are drawn
//! for a 24×24 viewBox with a 1.8-weight stroke at the normal icon size.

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
    FolderOpen,
}

impl Icon {
    fn data(self) -> &'static [u8] {
        match self {
            Self::Book => BOOK,
            Self::Grid => GRID,
            Self::List => LIST,
            Self::FileText => FILE_TEXT,
            Self::Page => PAGE,
            Self::Zoom => ZOOM,
            Self::Search => SEARCH,
            Self::Bookmark => BOOKMARK,
            Self::ChevronLeft => CHEVRON_LEFT,
            Self::ChevronRight => CHEVRON_RIGHT,
            Self::ChevronFirst => CHEVRON_FIRST,
            Self::ChevronLast => CHEVRON_LAST,
            Self::ChevronDown => CHEVRON_DOWN,
            Self::Minus => MINUS,
            Self::Plus => PLUS,
            Self::FitWidth => FIT_WIDTH,
            Self::FitPage => FIT_PAGE,
            Self::Focus => FOCUS,
            Self::Fullscreen => FULLSCREEN,
            Self::More => MORE,
            Self::Close => X,
            Self::Minimize => MINUS_WINDOW,
            Self::Maximize => SQUARE,
            Self::FolderOpen => FOLDER_OPEN,
        }
    }

    /// Paint the icon at `size` CSS pixels in `color`.
    pub fn element(self, size: f32, color: Rgba) -> AnyElement {
        svg()
            .data(self.data())
            .size(px(size))
            .flex_none()
            .text_color(color)
            .into_any_element()
    }
}
