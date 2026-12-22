//! Last-document state, kept in `%APPDATA%\rpdf\state.json`.
//!
//! Only the document that was active when the app closed is remembered: its
//! page, zoom mode, page theme, rail state and sidebar geometry/bookmarks.
//! Tabs are not restored; v2 is "last document only". The legacy `night`
//! boolean is still read to migrate old files to the Dark page theme.

use std::path::PathBuf;

use anyhow::{Context as _, Result};
use serde::{Deserialize, Serialize};

use crate::document::ReadingMode;
use crate::theme::{CornerStyle, ThemePreferences};

/// How the saved zoom value should be interpreted.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Fit {
    /// `zoom` is the exact CSS-pixels-per-point scale the reader was at.
    #[default]
    Custom,
    /// Fit the widest page to the viewport width.
    Width,
    /// Fit the tallest page inside the viewport.
    Page,
}

impl Fit {
    fn is_custom(&self) -> bool {
        *self == Self::Custom
    }
}

fn default_zoom() -> f32 {
    1.0
}

fn default_page() -> usize {
    1
}

/// Sidebar mode remembered across sessions.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum SidebarMode {
    #[default]
    Pages,
    Outline,
    Bookmarks,
    Search,
}

/// One user bookmark: a page in one document, remembered across sessions.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Bookmark {
    pub path: String,
    /// 1-based page number, like `page` in the pill.
    pub page: usize,
}

/// Highlighter ink colour for a marked passage. The actual wash is derived
/// from this over the page raster so text stays crisp on top of it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum HighlightColor {
    #[default]
    Yellow,
    Green,
    Blue,
    Pink,
    Purple,
    Orange,
}

impl HighlightColor {
    pub const ALL: [Self; 6] = [
        Self::Yellow,
        Self::Green,
        Self::Blue,
        Self::Pink,
        Self::Purple,
        Self::Orange,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::Yellow => "Yellow",
            Self::Green => "Green",
            Self::Blue => "Blue",
            Self::Pink => "Pink",
            Self::Purple => "Purple",
            Self::Orange => "Orange",
        }
    }

    pub fn slug(self) -> &'static str {
        match self {
            Self::Yellow => "yellow",
            Self::Green => "green",
            Self::Blue => "blue",
            Self::Pink => "pink",
            Self::Purple => "purple",
            Self::Orange => "orange",
        }
    }

    fn is_yellow(&self) -> bool {
        *self == Self::Yellow
    }
}

/// One highlighted passage: an inclusive character-cell range on one page of
/// one document, remembered across sessions.
///
/// Highlights live in `state.json` (like bookmarks) and are painted as masks
/// behind the page's ink, so the PDF on disk is never modified and nothing has
/// to be re-rasterized to add, remove or recolour one.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Highlight {
    pub path: String,
    /// 1-based page number, like [`Bookmark::page`].
    pub page: usize,
    /// Inclusive range in the page's extracted text cells.
    pub start: u32,
    pub end: u32,
    /// Highlighter colour; older files without it load as Yellow.
    #[serde(default)]
    pub color: HighlightColor,
}

fn default_sidebar_width() -> f32 {
    crate::theme::SIDEBAR_DEFAULT_W
}

fn is_default_sidebar_width(width: &f32) -> bool {
    (*width - default_sidebar_width()).abs() < 0.01
}

/// The JSON document written to `state.json`.
///
/// `page` is 1-based so the file reads like the page number in the status bar.
/// `fit` is omitted when the reader was at an explicit zoom, keeping the
/// common file small (`path`, `page`, `zoom`, `night`, `rail`). Sidebar
/// geometry and bookmarks are omitted at their defaults.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SavedState {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub path: Option<String>,
    #[serde(default = "default_page")]
    pub page: usize,
    #[serde(default = "default_zoom")]
    pub zoom: f32,
    #[serde(default)]
    pub night: bool,
    #[serde(default)]
    pub rail: bool,
    #[serde(default, skip_serializing_if = "Fit::is_custom")]
    pub fit: Fit,
    /// Per-document page theme. Omitted when Normal so files written by this
    /// version keep the five-field shape; older files with `night: true` and
    /// no `mode` migrate to Dark.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mode: Option<ReadingMode>,
    /// Sidebar width in CSS pixels; omitted at the default.
    #[serde(
        default = "default_sidebar_width",
        skip_serializing_if = "is_default_sidebar_width"
    )]
    pub sidebar_width: f32,
    /// Sidebar mode last shown; omitted for Pages.
    #[serde(default, skip_serializing_if = "is_pages_mode")]
    pub sidebar_mode: SidebarMode,
    /// User bookmarks across all documents (page jumps, not annotations).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub bookmarks: Vec<Bookmark>,
    /// User highlights across all documents; omitted when there are none.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub highlights: Vec<Highlight>,
    /// Highlighter colour used for new marks; omitted for the Yellow default.
    #[serde(default, skip_serializing_if = "HighlightColor::is_yellow")]
    pub highlight_color: HighlightColor,
    /// App theme selection; omitted for the OS-following System default.
    #[serde(default, skip_serializing_if = "ThemePreferences::is_default")]
    pub theme: ThemePreferences,
    /// Corner radius preset; omitted for the default Rounded style.
    #[serde(default, skip_serializing_if = "CornerStyle::is_default")]
    pub corner_style: CornerStyle,
    #[serde(default, skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    pub shortcuts: std::collections::BTreeMap<String, String>,
}

fn is_pages_mode(mode: &SidebarMode) -> bool {
    *mode == SidebarMode::Pages
}

impl Default for SavedState {
    fn default() -> Self {
        Self {
            path: None,
            page: default_page(),
            zoom: default_zoom(),
            night: false,
            rail: false,
            fit: Fit::Custom,
            mode: None,
            sidebar_width: default_sidebar_width(),
            sidebar_mode: SidebarMode::Pages,
            bookmarks: Vec::new(),
            highlights: Vec::new(),
            highlight_color: HighlightColor::default(),
            theme: ThemePreferences::default(),
            corner_style: CornerStyle::default(),
            shortcuts: Default::default(),
        }
    }
}

impl SavedState {
    pub fn path_buf(&self) -> Option<PathBuf> {
        self.path
            .as_deref()
            .filter(|path| !path.is_empty())
            .map(PathBuf::from)
    }

    /// The page theme to restore, migrating the old boolean night switch.
    pub fn reading_mode(&self) -> ReadingMode {
        match self.mode {
            Some(mode) => mode,
            None if self.night => ReadingMode::Dark,
            None => ReadingMode::Normal,
        }
    }
}

/// `%APPDATA%\rpdf\state.json` on Windows, with sensible fallbacks for the
/// other platforms and for environments without a roaming profile.
pub fn state_path() -> Option<PathBuf> {
    #[cfg(feature = "visual-tests")]
    if crate::app::visual_test() {
        return None;
    }
    if let Some(appdata) = std::env::var_os("APPDATA") {
        return Some(PathBuf::from(appdata).join("rpdf").join("state.json"));
    }
    if let Some(home) = std::env::var_os("HOME") {
        return Some(
            PathBuf::from(home)
                .join(".config")
                .join("rpdf")
                .join("state.json"),
        );
    }
    std::env::var_os("USERPROFILE").map(|profile| {
        PathBuf::from(profile)
            .join("AppData")
            .join("Roaming")
            .join("rpdf")
            .join("state.json")
    })
}

/// Read the saved state. A missing or malformed file is simply "nothing
/// saved": the reader starts at the empty state rather than showing an error.
pub fn load() -> SavedState {
    let Some(path) = state_path() else {
        return SavedState::default();
    };
    let Ok(bytes) = std::fs::read(path) else {
        return SavedState::default();
    };
    serde_json::from_slice(&bytes).unwrap_or_default()
}

/// Write `state` atomically enough that a crash mid-write cannot leave a
/// truncated `state.json` behind.
pub fn save(state: &SavedState) -> Result<()> {
    let Some(path) = state_path() else {
        return Ok(());
    };
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)
            .with_context(|| format!("Could not create {}", parent.display()))?;
    }

    let mut json = serde_json::to_vec(state).context("Could not encode reader state")?;
    json.push(b'\n');

    let tmp = path.with_extension("json.tmp");
    std::fs::write(&tmp, &json).with_context(|| format!("Could not write {}", tmp.display()))?;
    if std::fs::rename(&tmp, &path).is_err() {
        // A rename can fail if another process briefly holds the target; a
        // direct write still beats losing the state.
        let _ = std::fs::remove_file(&tmp);
        std::fs::write(&path, &json)
            .with_context(|| format!("Could not write {}", path.display()))?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn custom_state_keeps_the_five_field_shape() {
        let state = SavedState {
            path: Some(r"C:\books\book.pdf".to_string()),
            page: 8,
            zoom: 1.0,
            night: false,
            rail: false,
            fit: Fit::Custom,
            mode: None,
            ..SavedState::default()
        };
        let value: serde_json::Value =
            serde_json::from_slice(&serde_json::to_vec(&state).unwrap()).unwrap();
        let object = value.as_object().unwrap();
        assert_eq!(object.len(), 5);
        assert_eq!(object["page"], 8);
        assert_eq!(object["zoom"], 1.0);
        assert!(!object.contains_key("fit"));
    }

    #[test]
    fn fit_mode_is_serialized_when_needed() {
        let state = SavedState {
            path: Some(r"C:\books\book.pdf".to_string()),
            page: 3,
            zoom: 1.6,
            night: false,
            rail: true,
            fit: Fit::Width,
            mode: Some(ReadingMode::Sepia),
            sidebar_width: 260.0,
            sidebar_mode: SidebarMode::Outline,
            bookmarks: vec![Bookmark {
                path: r"C:\books\book.pdf".to_string(),
                page: 12,
            }],
            highlights: Vec::new(),
            highlight_color: HighlightColor::Yellow,
            corner_style: CornerStyle::default(),
            shortcuts: Default::default(),
            theme: ThemePreferences {
                mode: crate::theme::Appearance::Dark,
                dark: crate::theme::ThemeKind::NordDark,
                ..Default::default()
            },
        };
        let json = serde_json::to_string(&state).unwrap();
        assert!(json.contains(r#""fit":"width""#));
        assert!(json.contains(r#""mode":"sepia""#));
        let migrated: SavedState = serde_json::from_str(r#"{"theme":"nord-dark"}"#).unwrap();
        assert_eq!(migrated.theme, state.theme);
        let round: SavedState = serde_json::from_str(&json).unwrap();
        assert_eq!(state, round);
        let legacy: SavedState =
            serde_json::from_str(r#"{"path":"x.pdf","page":4,"zoom":1.5}"#).unwrap();
        assert_eq!(legacy.fit, Fit::Custom);
        assert!(!legacy.night);
        assert!(!legacy.rail);
        assert_eq!(legacy.reading_mode(), ReadingMode::Normal);
        let old_night: SavedState =
            serde_json::from_str(r#"{"path":"x.pdf","page":2,"night":true}"#).unwrap();
        assert_eq!(old_night.reading_mode(), ReadingMode::Dark);
    }

    #[test]
    fn sidebar_and_bookmarks_round_trip_and_migrate() {
        let state = SavedState {
            sidebar_width: 260.0,
            sidebar_mode: SidebarMode::Bookmarks,
            bookmarks: vec![Bookmark {
                path: "a.pdf".to_string(),
                page: 3,
            }],
            ..SavedState::default()
        };
        let json = serde_json::to_string(&state).unwrap();
        assert!(json.contains(r#""sidebar_mode":"bookmarks""#));
        assert!(json.contains(r#""sidebar_width":260"#));
        let round: SavedState = serde_json::from_str(&json).unwrap();
        assert_eq!(state, round);
        // Pre-redesign files load with the default geometry and no bookmarks.
        let legacy: SavedState =
            serde_json::from_str(r#"{"path":"a.pdf","page":2,"zoom":1.25}"#).unwrap();
        assert_eq!(legacy.sidebar_mode, SidebarMode::Pages);
        assert!((legacy.sidebar_width - default_sidebar_width()).abs() < 0.01);
        assert!(legacy.bookmarks.is_empty());
    }

    #[test]
    fn highlights_round_trip_and_are_omitted_when_empty() {
        let state = SavedState {
            highlights: vec![Highlight {
                path: r"C:\books\book.pdf".to_string(),
                page: 4,
                start: 17,
                end: 42,
                color: HighlightColor::Green,
            }],
            highlight_color: HighlightColor::Green,
            ..SavedState::default()
        };
        let json = serde_json::to_string(&state).unwrap();
        assert!(json.contains(
            r#""highlights":[{"path":"C:\\books\\book.pdf","page":4,"start":17,"end":42,"color":"green"}]"#
        ));
        assert!(json.contains(r#""highlight_color":"green""#));
        let round: SavedState = serde_json::from_str(&json).unwrap();
        assert_eq!(state, round);
        let empty = serde_json::to_string(&SavedState::default()).unwrap();
        assert!(!empty.contains("highlights"));
        assert!(!empty.contains("highlight_color"));
        // Older highlights without a colour load as Yellow, and the selected
        // colour defaults to Yellow too.
        let legacy: SavedState = serde_json::from_str(
            r#"{"path":"a.pdf","page":2,"highlights":[{"path":"a.pdf","page":2,"start":1,"end":3}]}"#,
        )
        .unwrap();
        assert_eq!(legacy.highlight_color, HighlightColor::Yellow);
        assert_eq!(legacy.highlights[0].color, HighlightColor::Yellow);
    }

    #[test]
    fn corner_style_round_trips_and_is_omitted_when_default() {
        for style in CornerStyle::ALL {
            let state = SavedState {
                corner_style: style,
                ..SavedState::default()
            };
            let json = serde_json::to_string(&state).unwrap();
            if style.is_default() {
                assert!(!json.contains("corner_style"));
            } else {
                assert!(json.contains(&format!(r#""corner_style":"{}""#, style.slug())));
            }
            let round: SavedState = serde_json::from_str(&json).unwrap();
            assert_eq!(round.corner_style, style);
        }
        // Files written before the setting existed load with rounded corners.
        let legacy: SavedState = serde_json::from_str(r#"{"path":"a.pdf","page":2}"#).unwrap();
        assert_eq!(legacy.corner_style, CornerStyle::Rounded);
    }
}
