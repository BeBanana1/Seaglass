//! The app's language (gitea#7): French or English. The effective language is decided here
//! (the setting, otherwise the system's display language); the UI receives it and only shows it.
//!
//! On the Rust side, it is used for the messages shown to the user (command errors, toasts)
//! and for the `locale` of the TIDAL requests whose content is written text (home, feed, mixes).

use std::sync::atomic::{AtomicU8, Ordering};

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
#[cfg_attr(
    test,
    derive(ts_rs::TS),
    ts(export, export_to = "../../src/lib/bindings/")
)]
pub enum Lang {
    #[default]
    Fr,
    En,
}

/// The user's setting; `System` follows the system's display language.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
#[cfg_attr(
    test,
    derive(ts_rs::TS),
    ts(export, export_to = "../../src/lib/bindings/")
)]
pub enum LanguagePref {
    #[default]
    System,
    Fr,
    En,
}

impl LanguagePref {
    pub fn resolve(self) -> Lang {
        match self {
            Self::System => system(),
            Self::Fr => Lang::Fr,
            Self::En => Lang::En,
        }
    }
}

static CURRENT: AtomicU8 = AtomicU8::new(0);

pub fn current() -> Lang {
    match CURRENT.load(Ordering::Relaxed) {
        1 => Lang::En,
        _ => Lang::Fr,
    }
}

pub fn set(lang: Lang) {
    CURRENT.store(lang as u8, Ordering::Relaxed);
}

/// Picks the text in the current language.
pub fn tr(fr: &'static str, en: &'static str) -> &'static str {
    match current() {
        Lang::Fr => fr,
        Lang::En => en,
    }
}

/// `locale` of the TIDAL requests: language of the titles of the home page, the feed and the mixes.
pub fn tidal_locale() -> &'static str {
    tr("fr_FR", "en_US")
}

/// Formatted message in the current language: `trf!("réseau : {}", "network: {}", e)`.
/// Both templates receive the same arguments.
macro_rules! trf {
    ($fr:literal, $en:literal $(, $arg:expr)* $(,)?) => {
        match $crate::i18n::current() {
            $crate::i18n::Lang::Fr => format!($fr $(, $arg)*),
            $crate::i18n::Lang::En => format!($en $(, $arg)*),
        }
    };
}
pub(crate) use trf;

/// French if the system's display language is French, English otherwise.
#[cfg(windows)]
fn system() -> Lang {
    use windows::Win32::Globalization::GetUserDefaultUILanguage;
    // Primary language = low 10 bits of the LANGID; LANG_FRENCH = 0x0c.
    // SAFETY: function with no argument and no shared state.
    let langid = unsafe { GetUserDefaultUILanguage() };
    if langid & 0x3ff == 0x0c {
        Lang::Fr
    } else {
        Lang::En
    }
}

/// Android (gitea#186): no `LANG` variable is set for an app, the language comes from
/// `java.util.Locale` (which also follows the language chosen for the app on Android 13+).
#[cfg(target_os = "android")]
fn system() -> Lang {
    match crate::android::system_language() {
        Ok(code) => from_code(&code),
        Err(e) => {
            tracing::warn!("unreadable system language: {e}");
            Lang::En
        }
    }
}

/// macOS (#371): an app started from the Finder has no `LANG`. The system's list starts with the
/// language chosen for the app in System Settings, if any.
#[cfg(target_os = "macos")]
fn system() -> Lang {
    let codes = objc2_foundation::NSLocale::preferredLanguages().to_vec();
    from_list(codes.iter().map(|code| code.to_string()))
}

/// First language of the list we have, as macOS chooses the one of its own panels in the app: German
/// then French gives French.
#[cfg(any(target_os = "macos", test))]
fn from_list(codes: impl IntoIterator<Item = String>) -> Lang {
    codes
        .into_iter()
        .find_map(|code| known(&code))
        .unwrap_or(Lang::En)
}

#[cfg(not(any(windows, target_os = "android", target_os = "macos")))]
fn system() -> Lang {
    let var = ["LC_ALL", "LC_MESSAGES", "LANG"]
        .iter()
        .find_map(|v| std::env::var(v).ok().filter(|s| !s.is_empty()))
        .unwrap_or_default();
    from_code(&var)
}

/// `fr`, `fr_CH.UTF-8`, `fr-FR`… → French; everything else → English.
#[cfg_attr(any(windows, target_os = "macos"), allow(dead_code))]
fn from_code(code: &str) -> Lang {
    known(code).unwrap_or(Lang::En)
}

/// `None` for a language the app does not have.
#[cfg_attr(windows, allow(dead_code))]
fn known(code: &str) -> Option<Lang> {
    let primary = code.split(['_', '-', '.', '@']).next().unwrap_or_default();
    if primary.eq_ignore_ascii_case("fr") {
        Some(Lang::Fr)
    } else if primary.eq_ignore_ascii_case("en") {
        Some(Lang::En)
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pref_serializes_lowercase() {
        assert_eq!(
            serde_json::to_string(&LanguagePref::System).unwrap(),
            "\"system\""
        );
        assert_eq!(
            serde_json::from_str::<LanguagePref>("\"en\"").unwrap(),
            LanguagePref::En
        );
        assert_eq!(serde_json::to_string(&Lang::Fr).unwrap(), "\"fr\"");
        assert!(serde_json::from_str::<LanguagePref>("\"de\"").is_err());
    }

    #[test]
    fn system_code_to_lang() {
        for fr in ["fr", "FR", "fr_CH.UTF-8", "fr-FR", "fr@euro"] {
            assert_eq!(from_code(fr), Lang::Fr, "{fr}");
        }
        for en in ["", "en", "en_US.UTF-8", "de", "fra", "C"] {
            assert_eq!(from_code(en), Lang::En, "{en}");
        }
    }

    #[test]
    fn first_known_language_of_the_list() {
        let lang = |codes: &[&str]| from_list(codes.iter().map(|code| code.to_string()));
        assert_eq!(lang(&["de-CH", "fr-CH", "en-US"]), Lang::Fr);
        assert_eq!(lang(&["de-CH", "en-US", "fr-CH"]), Lang::En);
        assert_eq!(lang(&["fr-CH", "en-US"]), Lang::Fr);
        assert_eq!(lang(&["de-CH", "it-CH"]), Lang::En);
        assert_eq!(lang(&[]), Lang::En);
    }

    #[test]
    fn explicit_pref_ignores_system() {
        assert_eq!(LanguagePref::Fr.resolve(), Lang::Fr);
        assert_eq!(LanguagePref::En.resolve(), Lang::En);
    }
}
