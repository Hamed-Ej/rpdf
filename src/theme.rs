use gpui::{Rgba, WindowAppearance, rgb, rgba};
use serde::{Deserialize, Serialize};

use crate::state::HighlightColor;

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

/// The user-selectable application theme, persisted in `state.json`.
/// `System` follows the OS light/dark appearance with the built-in
/// palettes; the rest pin a named community palette in a fixed variant.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum ThemeKind {
    #[default]
    System,
    CatppuccinMocha,
    CatppuccinLatte,
    NordDark,
    NordLight,
    GruvboxDark,
    GruvboxLight,
    SolarizedDark,
    SolarizedLight,
    TokyoNight,
    TokyoDay,
}

impl ThemeKind {
    pub fn is_system(&self) -> bool {
        *self == Self::System
    }

    pub fn label(&self) -> &'static str {
        match self {
            Self::System => "System",
            Self::CatppuccinMocha => "Catppuccin Mocha",
            Self::CatppuccinLatte => "Catppuccin Latte",
            Self::NordDark => "Nord Dark",
            Self::NordLight => "Nord Light",
            Self::GruvboxDark => "Gruvbox Dark",
            Self::GruvboxLight => "Gruvbox Light",
            Self::SolarizedDark => "Solarized Dark",
            Self::SolarizedLight => "Solarized Light",
            Self::TokyoNight => "Tokyo Night",
            Self::TokyoDay => "Tokyo Day",
        }
    }

    /// Stable identifier used for element ids in the settings dialog.
    pub fn slug(&self) -> &'static str {
        match self {
            Self::System => "system",
            Self::CatppuccinMocha => "catppuccin-mocha",
            Self::CatppuccinLatte => "catppuccin-latte",
            Self::NordDark => "nord-dark",
            Self::NordLight => "nord-light",
            Self::GruvboxDark => "gruvbox-dark",
            Self::GruvboxLight => "gruvbox-light",
            Self::SolarizedDark => "solarized-dark",
            Self::SolarizedLight => "solarized-light",
            Self::TokyoNight => "tokyo-night",
            Self::TokyoDay => "tokyo-day",
        }
    }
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

/// The hand-picked colours of a named palette: layered surfaces, ink/muted
/// text and the accent family. Everything else (hover/pressed washes, the
/// accent-derived selection, search amber) is derived uniformly in
/// [`Theme::from_palette`] so palettes stay one screenful each.
struct Palette {
    dark: bool,
    canvas: Rgba,
    titlebar: Rgba,
    toolbar: Rgba,
    sidebar: Rgba,
    statusbar: Rgba,
    surface: Rgba,
    surface_raised: Rgba,
    hairline: Rgba,
    ink: Rgba,
    muted: Rgba,
    accent: Rgba,
    accent_text: Rgba,
    accent_dim: Rgba,
    accent_ink: Rgba,
    danger: Rgba,
    paper: Rgba,
    skeleton: Rgba,
}

fn lerp_color(a: Rgba, b: Rgba, t: f32) -> Rgba {
    Rgba {
        r: a.r + (b.r - a.r) * t,
        g: a.g + (b.g - a.g) * t,
        b: a.b + (b.b - a.b) * t,
        a: a.a + (b.a - a.a) * t,
    }
}

fn with_alpha(color: Rgba, a: f32) -> Rgba {
    Rgba {
        r: color.r,
        g: color.g,
        b: color.b,
        a,
    }
}

impl Theme {
    /// Resolve a user-selected theme kind, falling back to the OS
    /// appearance for [`ThemeKind::System`].
    pub fn resolve(kind: ThemeKind, appearance: WindowAppearance) -> Self {
        match kind {
            ThemeKind::System => Self::for_appearance(appearance),
            ThemeKind::CatppuccinMocha => Self::from_palette(Palette {
                dark: true,
                canvas: rgb(0x11111b),
                titlebar: rgb(0x181825),
                toolbar: rgb(0x1e1e2e),
                sidebar: rgb(0x181825),
                statusbar: rgb(0x1e1e2e),
                surface: rgb(0x313244),
                surface_raised: rgb(0x45475a),
                hairline: rgb(0x3b3e4f),
                ink: rgb(0xcdd6f4),
                muted: rgb(0xa6adc8),
                accent: rgb(0xcba6f7),
                accent_text: rgb(0xcba6f7),
                accent_dim: rgb(0x3d3159),
                accent_ink: rgb(0x11111b),
                danger: rgb(0xf38ba8),
                paper: rgb(0xffffff),
                skeleton: rgb(0x313244),
            }),
            ThemeKind::CatppuccinLatte => Self::from_palette(Palette {
                dark: false,
                canvas: rgb(0xdce0e8),
                titlebar: rgb(0xe6e9ef),
                toolbar: rgb(0xeff1f5),
                sidebar: rgb(0xe6e9ef),
                statusbar: rgb(0xeff1f5),
                surface: rgb(0xccd0da),
                surface_raised: rgb(0xbcc0cc),
                hairline: rgb(0xbcc0cc),
                ink: rgb(0x4c4f69),
                muted: rgb(0x8c8fa1),
                accent: rgb(0x8839ef),
                accent_text: rgb(0x8839ef),
                accent_dim: rgb(0xe2d5fc),
                accent_ink: rgb(0xeff1f5),
                danger: rgb(0xd20f39),
                paper: rgb(0xffffff),
                skeleton: rgb(0xccd0da),
            }),
            ThemeKind::NordDark => Self::from_palette(Palette {
                dark: true,
                canvas: rgb(0x2e3440),
                titlebar: rgb(0x3b4252),
                toolbar: rgb(0x3b4252),
                sidebar: rgb(0x343b48),
                statusbar: rgb(0x3b4252),
                surface: rgb(0x434c5e),
                surface_raised: rgb(0x4c566a),
                hairline: rgb(0x556176),
                ink: rgb(0xd8dee9),
                muted: rgb(0xa7aebe),
                accent: rgb(0x88c0d0),
                accent_text: rgb(0x9cc9d8),
                accent_dim: rgb(0x3d5563),
                accent_ink: rgb(0x2e3440),
                danger: rgb(0xbf616a),
                paper: rgb(0xeceff4),
                skeleton: rgb(0xd8dee9),
            }),
            ThemeKind::NordLight => Self::from_palette(Palette {
                dark: false,
                canvas: rgb(0xd8dee9),
                titlebar: rgb(0xe5e9f0),
                toolbar: rgb(0xeceff4),
                sidebar: rgb(0xe5e9f0),
                statusbar: rgb(0xeceff4),
                surface: rgb(0xccd4e2),
                surface_raised: rgb(0xbcc7d8),
                hairline: rgb(0xaebacd),
                ink: rgb(0x2e3440),
                muted: rgb(0x6d7789),
                accent: rgb(0x5e81ac),
                accent_text: rgb(0x5e81ac),
                accent_dim: rgb(0xd5e2ef),
                accent_ink: rgb(0xeceff4),
                danger: rgb(0xbf616a),
                paper: rgb(0xeceff4),
                skeleton: rgb(0xd8dee9),
            }),
            ThemeKind::GruvboxDark => Self::from_palette(Palette {
                dark: true,
                canvas: rgb(0x282828),
                titlebar: rgb(0x32302f),
                toolbar: rgb(0x3c3836),
                sidebar: rgb(0x2e2b29),
                statusbar: rgb(0x3c3836),
                surface: rgb(0x504945),
                surface_raised: rgb(0x665c54),
                hairline: rgb(0x5b534c),
                ink: rgb(0xebdbb2),
                muted: rgb(0xa89984),
                accent: rgb(0xfe8019),
                accent_text: rgb(0xfc9822),
                accent_dim: rgb(0x684224),
                accent_ink: rgb(0x282828),
                danger: rgb(0xfb4934),
                paper: rgb(0xfbf1c7),
                skeleton: rgb(0xd5c4a1),
            }),
            ThemeKind::GruvboxLight => Self::from_palette(Palette {
                dark: false,
                canvas: rgb(0xe3d5ae),
                titlebar: rgb(0xefe3bb),
                toolbar: rgb(0xfbf1c7),
                sidebar: rgb(0xece0b8),
                statusbar: rgb(0xfbf1c7),
                surface: rgb(0xe2d2a4),
                surface_raised: rgb(0xd3bd8d),
                hairline: rgb(0xc9b183),
                ink: rgb(0x3c3836),
                muted: rgb(0x7c6f64),
                accent: rgb(0xaf3a03),
                accent_text: rgb(0xaf3a03),
                accent_dim: rgb(0xf0d8ae),
                accent_ink: rgb(0xfbf1c7),
                danger: rgb(0x9d0006),
                paper: rgb(0xfdf6dd),
                skeleton: rgb(0xebdbb2),
            }),
            ThemeKind::SolarizedDark => Self::from_palette(Palette {
                dark: true,
                canvas: rgb(0x002b36),
                titlebar: rgb(0x073642),
                toolbar: rgb(0x0b3d4d),
                sidebar: rgb(0x06313f),
                statusbar: rgb(0x0b3d4d),
                surface: rgb(0x0d4457),
                surface_raised: rgb(0x12566d),
                hairline: rgb(0x146075),
                ink: rgb(0x93a1a1),
                muted: rgb(0x657b83),
                accent: rgb(0x268bd2),
                accent_text: rgb(0x5ca8df),
                accent_dim: rgb(0x0d3a52),
                accent_ink: rgb(0xfdf6e3),
                danger: rgb(0xdc322f),
                paper: rgb(0xfdf6e3),
                skeleton: rgb(0xeee8d5),
            }),
            ThemeKind::SolarizedLight => Self::from_palette(Palette {
                dark: false,
                canvas: rgb(0xeee8d5),
                titlebar: rgb(0xf7f0da),
                toolbar: rgb(0xfdf6e3),
                sidebar: rgb(0xf3ecd7),
                statusbar: rgb(0xfdf6e3),
                surface: rgb(0xeee8d5),
                surface_raised: rgb(0xe2d9bd),
                hairline: rgb(0xd8cfae),
                ink: rgb(0x4a6068),
                muted: rgb(0x839496),
                accent: rgb(0x268bd2),
                accent_text: rgb(0x1e74b5),
                accent_dim: rgb(0xcfe4f3),
                accent_ink: rgb(0xfdf6e3),
                danger: rgb(0xdc322f),
                paper: rgb(0xfefaf0),
                skeleton: rgb(0xeee8d5),
            }),
            ThemeKind::TokyoNight => Self::from_palette(Palette {
                dark: true,
                canvas: rgb(0x16161e),
                titlebar: rgb(0x1a1b26),
                toolbar: rgb(0x1f2335),
                sidebar: rgb(0x1a1b26),
                statusbar: rgb(0x1f2335),
                surface: rgb(0x292e42),
                surface_raised: rgb(0x3b4261),
                hairline: rgb(0x343b58),
                ink: rgb(0xc0caf5),
                muted: rgb(0x828bb0),
                accent: rgb(0x7aa2f7),
                accent_text: rgb(0x93aefa),
                accent_dim: rgb(0x2c3a63),
                accent_ink: rgb(0x16161e),
                danger: rgb(0xf7768e),
                paper: rgb(0xffffff),
                skeleton: rgb(0x292e42),
            }),
            ThemeKind::TokyoDay => Self::from_palette(Palette {
                dark: false,
                canvas: rgb(0xccd1e0),
                titlebar: rgb(0xe1e2e7),
                toolbar: rgb(0xe9ebf1),
                sidebar: rgb(0xdde0e9),
                statusbar: rgb(0xe9ebf1),
                surface: rgb(0xc9cedd),
                surface_raised: rgb(0xb3bbd2),
                hairline: rgb(0xa5aeca),
                ink: rgb(0x3760bf),
                muted: rgb(0x6a78a8),
                accent: rgb(0x2e7de9),
                accent_text: rgb(0x2e7de9),
                accent_dim: rgb(0xd2e0f9),
                accent_ink: rgb(0xffffff),
                danger: rgb(0xf52a65),
                paper: rgb(0xffffff),
                skeleton: rgb(0xd6dae3),
            }),
        }
    }

    fn from_palette(p: Palette) -> Self {
        let (search_hit, search_hit_current, search_accent) = if p.dark {
            (rgba(0xffc85738), rgba(0xffc85780), rgb(0xffc857))
        } else {
            (rgba(0xf5c5424d), rgba(0xf5c54299), rgb(0xb45309))
        };
        Self {
            canvas: p.canvas,
            titlebar: p.titlebar,
            toolbar: p.toolbar,
            sidebar: p.sidebar,
            statusbar: p.statusbar,
            surface: p.surface,
            surface_raised: p.surface_raised,
            hover: with_alpha(p.ink, 0.08),
            pressed: with_alpha(p.ink, 0.14),
            hairline: p.hairline,
            ink: p.ink,
            muted: p.muted,
            accent: p.accent,
            accent_text: p.accent_text,
            accent_dim: p.accent_dim,
            accent_ink: p.accent_ink,
            accent_soft: with_alpha(p.accent, 0.20),
            focus: p.accent,
            selection: with_alpha(p.accent, 0.35),
            search_hit,
            search_hit_current,
            search_accent,
            paper: p.paper,
            page_border: with_alpha(p.ink, 0.12),
            skeleton: p.skeleton,
            pdf_badge: p.accent,
            danger: p.danger,
            caption_close_hover: rgb(0xe81123),
        }
    }

    /// Per-channel blend toward `other` for animated theme switches.
    pub fn blended(self, other: Theme, t: f32) -> Theme {
        let t = t.clamp(0.0, 1.0);
        Self {
            canvas: lerp_color(self.canvas, other.canvas, t),
            titlebar: lerp_color(self.titlebar, other.titlebar, t),
            toolbar: lerp_color(self.toolbar, other.toolbar, t),
            sidebar: lerp_color(self.sidebar, other.sidebar, t),
            statusbar: lerp_color(self.statusbar, other.statusbar, t),
            surface: lerp_color(self.surface, other.surface, t),
            surface_raised: lerp_color(self.surface_raised, other.surface_raised, t),
            hover: lerp_color(self.hover, other.hover, t),
            pressed: lerp_color(self.pressed, other.pressed, t),
            hairline: lerp_color(self.hairline, other.hairline, t),
            ink: lerp_color(self.ink, other.ink, t),
            muted: lerp_color(self.muted, other.muted, t),
            accent: lerp_color(self.accent, other.accent, t),
            accent_text: lerp_color(self.accent_text, other.accent_text, t),
            accent_dim: lerp_color(self.accent_dim, other.accent_dim, t),
            accent_ink: lerp_color(self.accent_ink, other.accent_ink, t),
            accent_soft: lerp_color(self.accent_soft, other.accent_soft, t),
            focus: lerp_color(self.focus, other.focus, t),
            selection: lerp_color(self.selection, other.selection, t),
            search_hit: lerp_color(self.search_hit, other.search_hit, t),
            search_hit_current: lerp_color(self.search_hit_current, other.search_hit_current, t),
            search_accent: lerp_color(self.search_accent, other.search_accent, t),
            paper: lerp_color(self.paper, other.paper, t),
            page_border: lerp_color(self.page_border, other.page_border, t),
            skeleton: lerp_color(self.skeleton, other.skeleton, t),
            pdf_badge: lerp_color(self.pdf_badge, other.pdf_badge, t),
            danger: lerp_color(self.danger, other.danger, t),
            caption_close_hover: lerp_color(self.caption_close_hover, other.caption_close_hover, t),
        }
    }

    /// The accent and ink colours as 8-bit RGB, used to paint the window icon.
    pub fn icon_colors(&self) -> ([u8; 3], [u8; 3]) {
        (rgb8(self.accent), rgb8(self.accent_ink))
    }

    /// Identifies the icon this palette produces, so the platform layer can
    /// cache one icon per palette instead of rebuilding it on every frame.
    pub fn icon_key(&self) -> (u32, u32) {
        let (accent, ink) = self.icon_colors();
        (pack_rgb(accent), pack_rgb(ink))
    }
}

fn rgb8(color: Rgba) -> [u8; 3] {
    [
        (color.r * 255.0).round() as u8,
        (color.g * 255.0).round() as u8,
        (color.b * 255.0).round() as u8,
    ]
}

fn pack_rgb(rgb: [u8; 3]) -> u32 {
    u32::from_be_bytes([0, rgb[0], rgb[1], rgb[2]])
}

/// Highlighter ink behind page text: straight RGB plus a wash alpha. Dark
/// page themes use a lighter alpha so the tint reads as a muted marker over
/// the dark paper while the light text stays crisp above it.
pub fn highlight_wash(color: HighlightColor, dark_page: bool) -> ([u8; 3], f32) {
    let (rgb, alpha) = match color {
        HighlightColor::Yellow => ([0xff, 0xd4, 0x3b], 0.62),
        HighlightColor::Green => ([0x4c, 0xd9, 0x64], 0.48),
        HighlightColor::Blue => ([0x4d, 0xab, 0xf7], 0.44),
        HighlightColor::Pink => ([0xff, 0x8f, 0xab], 0.55),
        HighlightColor::Purple => ([0xb1, 0x97, 0xfc], 0.50),
        HighlightColor::Orange => ([0xff, 0xa9, 0x4d], 0.58),
    };
    (rgb, if dark_page { alpha * 0.58 } else { alpha })
}

/// Opaque swatch colour for highlighter pickers in the chrome.
pub fn highlight_swatch(color: HighlightColor) -> Rgba {
    match color {
        HighlightColor::Yellow => rgb(0xf5c518),
        HighlightColor::Green => rgb(0x4ade80),
        HighlightColor::Blue => rgb(0x38bdf8),
        HighlightColor::Pink => rgb(0xf472b6),
        HighlightColor::Purple => rgb(0xa78bfa),
        HighlightColor::Orange => rgb(0xfb923c),
    }
}
