use gpui::{Rgba, WindowAppearance, rgb, rgba};

/// The UI typeface, bundled in `assets/fonts` and registered at startup.
pub const FONT_FAMILY: &str = "Geist";

/// Type scale for the chrome, in CSS pixels. The document has its own type.
pub const TEXT_WORDMARK: f32 = 13.0;
pub const TEXT_LABEL: f32 = 12.5;
pub const TEXT_PAGE: f32 = 12.0;
pub const TEXT_CAPTION: f32 = 11.0;

/// A quiet, glass-first palette with a single accent colour.
///
/// Chrome surfaces are translucent so the page shows through them as it scrolls
/// underneath; `hover` is an overlay rather than a colour, so it behaves the same
/// over a light or dark surface.
#[derive(Clone, Copy)]
pub struct Theme {
    /// App background behind the page. Slightly translucent so the window
    /// backdrop tints the gutters.
    pub canvas: Rgba,
    /// Chrome surface: header, pill, rails, banners.
    pub glass: Rgba,
    /// Hover/pressed overlay painted on top of chrome surfaces.
    pub hover: Rgba,
    /// Hairline borders and separators.
    pub hairline: Rgba,
    /// Primary text and icons.
    pub ink: Rgba,
    /// Secondary text, hints, disabled controls.
    pub muted: Rgba,
    /// The only hue in the app.
    pub accent: Rgba,
    /// Text drawn on `accent`.
    pub accent_ink: Rgba,
    /// Translucent accent wash for search hits and text selection.
    pub accent_soft: Rgba,
    /// Paper colour (matches the raster background).
    pub paper: Rgba,
    /// Opaque version of the canvas, for text drawn on `ink`.
    /// Placeholder block while a page is rasterizing.
    pub skeleton: Rgba,
    /// Error text.
    pub danger: Rgba,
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
            canvas: rgba(0xf4f4f2fa),
            glass: rgba(0xffffffeb),
            hover: rgba(0x0000000d),
            hairline: rgba(0x00000014),
            ink: rgb(0x18181b),
            muted: rgb(0x71717a),
            accent: rgb(0x4f46e5),
            accent_ink: rgb(0xffffff),
            accent_soft: rgba(0x4f46e524),
            paper: rgb(0xffffff),
            skeleton: rgb(0xe9e9e7),
            danger: rgb(0xdc2626),
        }
    }

    pub fn dark() -> Self {
        Self {
            canvas: rgba(0x0e0e10fa),
            glass: rgba(0x1b1b21e0),
            hover: rgba(0xffffff14),
            hairline: rgba(0xffffff17),
            ink: rgb(0xf4f4f5),
            muted: rgb(0x8a8a93),
            accent: rgb(0x818cf8),
            accent_ink: rgb(0x0e0e10),
            accent_soft: rgba(0x818cf838),
            paper: rgb(0xffffff),
            skeleton: rgb(0x1f1f23),
            danger: rgb(0xf87171),
        }
    }
}
