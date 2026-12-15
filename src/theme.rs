use gpui::{Rgba, WindowAppearance, rgb};

/// A small, monochrome-first palette with a single accent colour.
/// Kept deliberately tiny so the UI stays quiet and the page stays the hero.
#[derive(Clone, Copy)]
pub struct Theme {
    /// App background behind the page.
    pub canvas: Rgba,
    /// Paper colour (matches the raster background).
    pub paper: Rgba,
    /// Primary text and icons.
    pub ink: Rgba,
    /// Secondary text, hints, disabled controls.
    pub muted: Rgba,
    /// Hairline borders.
    pub hairline: Rgba,
    /// Single accent used sparingly (progress, focus).
    pub accent: Rgba,
    /// Floating control surface.
    pub surface: Rgba,
    /// Hover state for controls.
    pub surface_hover: Rgba,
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
            canvas: rgb(0xf4f4f2),
            paper: rgb(0xffffff),
            ink: rgb(0x18181b),
            muted: rgb(0x71717a),
            hairline: rgb(0xe4e4e7),
            accent: rgb(0x4f46e5),
            surface: rgb(0xffffff),
            surface_hover: rgb(0xf4f4f5),
            skeleton: rgb(0xe9e9e7),
            danger: rgb(0xdc2626),
        }
    }

    pub fn dark() -> Self {
        Self {
            canvas: rgb(0x0e0e10),
            paper: rgb(0xffffff),
            ink: rgb(0xf4f4f5),
            muted: rgb(0x8a8a93),
            hairline: rgb(0x27272a),
            accent: rgb(0x818cf8),
            surface: rgb(0x18181b),
            surface_hover: rgb(0x27272a),
            skeleton: rgb(0x1f1f23),
            danger: rgb(0xf87171),
        }
    }
}
