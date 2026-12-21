//! Lightweight localization support (English and Brazilian Portuguese).
//!
//! When `state.json` has no explicit `language` preference, the reader falls
//! back to the operating system locale (`pt-BR` for Portuguese systems, `en`
//! otherwise). Users can switch languages at any time in Settings.

use serde::{Deserialize, Serialize};

use crate::document::ReadingMode;
use crate::state::HighlightColor;
use crate::theme::Appearance;
use crate::update::Status as UpdateStatus;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Language {
    #[default]
    En,
    PtBr,
}

impl Language {
    pub const ALL: [Self; 2] = [Self::En, Self::PtBr];

    pub fn label(self) -> &'static str {
        match self {
            Self::En => "English",
            Self::PtBr => "Português (BR)",
        }
    }

    pub fn slug(self) -> &'static str {
        match self {
            Self::En => "en",
            Self::PtBr => "pt-br",
        }
    }

    /// Best-effort detection of the OS UI language.
    pub fn detect_system() -> Self {
        #[cfg(windows)]
        {
            if let Some(tag) = windows_locale_tag() {
                return from_locale_tag(&tag);
            }
        }
        for key in ["LC_ALL", "LC_MESSAGES", "LANG"] {
            if let Ok(val) = std::env::var(key)
                && !val.trim().is_empty()
            {
                return from_locale_tag(&val);
            }
        }
        Self::En
    }
}

pub fn from_locale_tag(tag: &str) -> Language {
    let lower = tag.trim().to_ascii_lowercase();
    if lower.starts_with("pt") {
        Language::PtBr
    } else {
        Language::En
    }
}

#[cfg(windows)]
fn windows_locale_tag() -> Option<String> {
    unsafe extern "system" {
        fn GetUserDefaultLocaleName(locale_name: *mut u16, cch_locale_name: i32) -> i32;
    }
    const LOCALE_NAME_MAX_LENGTH: usize = 85;
    let mut buf = [0u16; LOCALE_NAME_MAX_LENGTH];
    // SAFETY: `buf` is valid for writes of `LOCALE_NAME_MAX_LENGTH` UTF-16 code units.
    let len = unsafe { GetUserDefaultLocaleName(buf.as_mut_ptr(), buf.len() as i32) };
    if len <= 1 {
        return None;
    }
    Some(String::from_utf16_lossy(&buf[..(len as usize - 1)]))
}

/// Select the localized string for `lang`.
#[inline]
pub fn pick<'a>(lang: Language, en: &'a str, pt_br: &'a str) -> &'a str {
    match lang {
        Language::En => en,
        Language::PtBr => pt_br,
    }
}

pub fn reading_mode_label(mode: ReadingMode, lang: Language) -> &'static str {
    match mode {
        ReadingMode::Normal => pick(lang, "Normal", "Normal"),
        ReadingMode::Dim => pick(lang, "Dim", "Suave"),
        ReadingMode::Dark => pick(lang, "Dark", "Escuro"),
        ReadingMode::Sepia => pick(lang, "Sepia", "Sépia"),
    }
}

pub fn highlight_color_label(color: HighlightColor, lang: Language) -> &'static str {
    match color {
        HighlightColor::Yellow => pick(lang, "Yellow", "Amarelo"),
        HighlightColor::Green => pick(lang, "Green", "Verde"),
        HighlightColor::Blue => pick(lang, "Blue", "Azul"),
        HighlightColor::Pink => pick(lang, "Pink", "Rosa"),
        HighlightColor::Purple => pick(lang, "Purple", "Roxo"),
        HighlightColor::Orange => pick(lang, "Orange", "Laranja"),
    }
}

pub fn appearance_label(mode: Appearance, lang: Language) -> &'static str {
    match mode {
        Appearance::System => pick(lang, "System", "Sistema"),
        Appearance::Dark => pick(lang, "Dark", "Escuro"),
        Appearance::Light => pick(lang, "Light", "Claro"),
    }
}

pub fn update_status_label(status: &UpdateStatus, lang: Language) -> String {
    match status {
        UpdateStatus::Idle if crate::update::AUTOMATIC => pick(
            lang,
            "Automatic updates on",
            "Atualizações automáticas ativadas",
        )
        .into(),
        UpdateStatus::Idle => pick(
            lang,
            "Development build · check only",
            "Versão de desenvolvimento · apenas verificação",
        )
        .into(),
        UpdateStatus::Checking => {
            pick(lang, "Checking for updates…", "Verificando atualizações…").into()
        }
        UpdateStatus::Current => pick(lang, "Up to date", "Atualizado").into(),
        UpdateStatus::Available(v) => match lang {
            Language::En => format!("v{v} available · check only"),
            Language::PtBr => format!("v{v} disponível · apenas verificação"),
        },
        UpdateStatus::Installed(v) => match lang {
            Language::En => format!("v{v} installed · reopen to use"),
            Language::PtBr => format!("v{v} instalada · reabra para usar"),
        },
        UpdateStatus::Failed => pick(
            lang,
            "Update failed · try again",
            "Falha ao atualizar · tente novamente",
        )
        .into(),
    }
}

#[cfg(test)]
mod tests {
    use super::{Language, from_locale_tag};

    #[test]
    fn detects_portuguese_locale_tags() {
        assert_eq!(from_locale_tag("pt-BR"), Language::PtBr);
        assert_eq!(from_locale_tag("pt_BR.UTF-8"), Language::PtBr);
        assert_eq!(from_locale_tag("pt"), Language::PtBr);
        assert_eq!(from_locale_tag("en-US"), Language::En);
        assert_eq!(from_locale_tag(""), Language::En);
    }

    #[test]
    fn language_round_trips_in_json() {
        let json = serde_json::to_string(&Language::PtBr).unwrap();
        assert_eq!(json, r#""pt-br""#);
        let parsed: Language = serde_json::from_str(&json).unwrap();
        assert_eq!(parsed, Language::PtBr);
    }
}
