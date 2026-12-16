use gpui::{Rgba, WindowAppearance, rgb, rgba};

/// The UI typeface, bundled in `assets/fonts` and registered at startup.
pub const FONT_FAMILY: &str = "Geist";

/// Type scale for the chrome, in CSS pixels. The document has its own type.
pub const TEXT_WORDMARK: f32 = 14.0;
pub const TEXT_TAB: f32 = 12.0;
pub const TEXT_LABEL: f32 = 12.0;
pub const TEXT_PAGE: f32 = 12.0;
pub const TEXT_CAPTION: f32 = 10.5;
pub const TEXT_STATUS: f32 = 12.0;
pub const TEXT_SIDEBAR: f32 = 11.5;

// ---------------------------------------------------------------------------
// Design tokens. Every chrome surface, state and dimension in the reader is
// derived from these constants so the title bar, toolbar, sidebar and status
// bar read as one application. Spacing follows an 8-point grid (4 px half
// step); radii stay small — pages are the only element allowed a shadow.

/// Half-step of the spacing grid, in CSS pixels.
pub const SPACE_1: f32 = 4.0;
pub const SPACE_2: f32 = 8.0;
pub const SPACE_3: f32 = 12.0;
pub const SPACE_4: f32 = 16.0;
pub const SPACE_5: f32 = 20.0;
#[allow(dead_code)]
pub const SPACE_6: f32 = 24.0;

/// Window title bar (identity, document tabs, window controls).
pub const TITLEBAR_H: f32 = 40.0;
/// Main toolbar, directly below the title bar.
pub const TOOLBAR_H: f32 = 52.0;
/// Bottom status bar.
pub const STATUSBAR_H: f32 = 36.0;
/// Height of every toolbar control.
pub const CONTROL_H: f32 = 34.0;
/// Width of an icon-only toolbar control (slightly wider than tall).
pub const CONTROL_W: f32 = 38.0;
/// Height of a document tab chip.
pub const TAB_H: f32 = 28.0;
/// Size of a sidebar mode tile (icon + label).
pub const SIDEBAR_TILE_H: f32 = 52.0;
/// Width of a sidebar thumbnail at the default sidebar width.
pub const THUMB_W: f32 = 132.0;
/// Height of the page-number badge below each thumbnail.
pub const THUMB_BADGE_H: f32 = 22.0;
/// Sidebar width limits.
pub const SIDEBAR_MIN_W: f32 = 196.0;
pub const SIDEBAR_MAX_W: f32 = 340.0;
pub const SIDEBAR_DEFAULT_W: f32 = 280.0;
/// Icon size inside toolbar controls.
pub const ICON_SIZE: f32 = 19.0;
/// Icon size in the title bar (app mark, window controls, tab close).
pub const ICON_SIZE_SMALL: f32 = 12.0;
/// Corner radius for buttons and inputs.
pub const RADIUS_CONTROL: f32 = 9.0;
/// Corner radius for menus and popovers.
pub const RADIUS_PANEL: f32 = 10.0;
/// Corner radius of a rendered PDF page card.
pub const RADIUS_PAGE: f32 = 4.0;

/// A warm orange-on-black palette with a single orange accent.
///
/// Surfaces are opaque and layered (canvas → titlebar/toolbar/sidebar →
/// secondary surface) so the frame reads as solid application chrome rather
/// than glass floating over the document. `hover` and `pressed` are overlays
/// rather than colours, so they behave the same over any surface.
#[derive(Clone, Copy)]
pub struct Theme {
    /// App background behind the pages.
    pub canvas: Rgba,
    /// Window title bar surface.
    pub titlebar: Rgba,
    /// Main toolbar surface.
    pub toolbar: Rgba,
    /// Sidebar surface.
    pub sidebar: Rgba,
    /// Bottom status bar surface.
    pub statusbar: Rgba,
    /// Secondary surface: search field, raised buttons, inactive badges.
    pub surface: Rgba,
    /// Active document tab and raised chrome.
    pub surface_raised: Rgba,
    /// Hover overlay painted on top of chrome surfaces.
    pub hover: Rgba,
    /// Pressed overlay, stronger than `hover`.
    pub pressed: Rgba,
    /// Hairline borders and separators.
    pub hairline: Rgba,
    /// Primary text and icons.
    pub ink: Rgba,
    /// Secondary text, hints, disabled controls.
    pub muted: Rgba,
    /// The only hue in the app.
    pub accent: Rgba,
    /// Accent-coloured text and icons on dark/soft accent surfaces.
    pub accent_text: Rgba,
    /// Deep accent wash for the active sidebar tile and active toolbar modes.
    pub accent_dim: Rgba,
    /// Text drawn on `accent`.
    pub accent_ink: Rgba,
    /// Translucent accent wash for selected rows and field selection.
    pub accent_soft: Rgba,
    /// Focus indicator colour (the accent, at full strength).
    pub focus: Rgba,
    /// Text selection wash over page text (accent at about 35% alpha).
    pub selection: Rgba,
    /// Every search match, a low-alpha golden wash.
    pub search_hit: Rgba,
    /// The current search match, a stronger golden wash.
    pub search_hit_current: Rgba,
    /// Golden outline used around the current search match.
    pub search_accent: Rgba,
    /// Paper colour (matches the raster background).
    pub paper: Rgba,
    /// Subtle outline around a rendered page card.
    pub page_border: Rgba,
    /// Placeholder block while a page is rasterizing.
    pub skeleton: Rgba,
    /// Error text.
    pub danger: Rgba,
    /// Red PDF file badge in the title bar.
    pub pdf_badge: Rgba,
    /// Close-button hover wash (system caption red).
    pub caption_close_hover: Rgba,
}

impl Theme {
    pub fn for_appearance(appearance: WindowAppearance) -> Self {
        match appearance {
            WindowAppearance::Dark | WindowAppearance::VibrantDark => Self::dark(),
            WindowAppearance::Light | WindowAppearance::VibrantLight => Self::light(),
        }
    }

    pub fn light() -> Self {
        Self {
            canvas: rgb(0xf4f0eb),
            titlebar: rgb(0xfbf9f6),
            toolbar: rgb(0xffffff),
            sidebar: rgb(0xf8f4ef),
            statusbar: rgb(0xfbf8f5),
            surface: rgb(0xf2ece5),
            surface_raised: rgb(0xece3d9),
            hover: rgba(0x1c120a14),
            pressed: rgba(0x1c120a1f),
            hairline: rgb(0xe4dad0),
            ink: rgb(0x1f1812),
            muted: rgb(0x7f7165),
            accent: rgb(0xf26b12),
            accent_text: rgb(0xc2410c),
            accent_dim: rgb(0xfce4d2),
            accent_ink: rgb(0x1a0d02),
            accent_soft: rgba(0xf26b1233),
            focus: rgb(0xea580c),
            selection: rgba(0xf9731659),
            search_hit: rgba(0xf5c5424d),
            search_hit_current: rgba(0xf5c54299),
            search_accent: rgb(0xb45309),
            paper: rgb(0xffffff),
            page_border: rgba(0x0000001a),
            skeleton: rgb(0xe8e0d7),
            danger: rgb(0xdc2626),
            pdf_badge: rgb(0xf26b12),
            caption_close_hover: rgb(0xe81123),
        }
    }

    pub fn dark() -> Self {
        Self {
            canvas: rgb(0x0d0b09),
            titlebar: rgb(0x110f0d),
            toolbar: rgb(0x17130f),
            sidebar: rgb(0x14110e),
            statusbar: rgb(0x15120f),
            surface: rgb(0x221c17),
            surface_raised: rgb(0x2d251e),
            hover: rgba(0xffffff14),
            pressed: rgba(0xffffff24),
            hairline: rgb(0x30271f),
            ink: rgb(0xf3ece4),
            muted: rgb(0x9c8f83),
            accent: rgb(0xff7a1a),
            accent_text: rgb(0xffa45c),
            accent_dim: rgb(0x3e2515),
            accent_ink: rgb(0x1a0d02),
            accent_soft: rgba(0xff7a1a33),
            focus: rgb(0xff9a4d),
            selection: rgba(0xff7a1a59),
            search_hit: rgba(0xffc85738),
            search_hit_current: rgba(0xffc85780),
            search_accent: rgb(0xffc857),
            paper: rgb(0xffffff),
            page_border: rgba(0x00000066),
            skeleton: rgb(0x241e18),
            danger: rgb(0xf26d6d),
            pdf_badge: rgb(0xff7a1a),
            caption_close_hover: rgb(0xe81123),
        }
    }
}
