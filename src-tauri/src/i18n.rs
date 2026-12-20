//! Translations for the tray, shared with the frontend through `src/locales`.

use std::collections::HashMap;
use std::sync::OnceLock;

/// Every locale file, embedded. Regenerate this list when a locale is added.
const LOCALES: &[(&str, &str)] = &[
    ("bg_BG", include_str!("../../src/locales/bg_BG.json")),
    ("de_DE", include_str!("../../src/locales/de_DE.json")),
    ("en", include_str!("../../src/locales/en.json")),
    ("es_ES", include_str!("../../src/locales/es_ES.json")),
    ("fa_IR", include_str!("../../src/locales/fa_IR.json")),
    ("fr_FR", include_str!("../../src/locales/fr_FR.json")),
    ("id_ID", include_str!("../../src/locales/id_ID.json")),
    ("it_IT", include_str!("../../src/locales/it_IT.json")),
    ("ja_JP", include_str!("../../src/locales/ja_JP.json")),
    ("ko_KR", include_str!("../../src/locales/ko_KR.json")),
    ("pl_PL", include_str!("../../src/locales/pl_PL.json")),
    ("pt_BR", include_str!("../../src/locales/pt_BR.json")),
    ("pt_PT", include_str!("../../src/locales/pt_PT.json")),
    ("ru_RU", include_str!("../../src/locales/ru_RU.json")),
    ("tr_TR", include_str!("../../src/locales/tr_TR.json")),
    ("uk_UA", include_str!("../../src/locales/uk_UA.json")),
    ("zh_CN", include_str!("../../src/locales/zh_CN.json")),
    ("zh_TW", include_str!("../../src/locales/zh_TW.json")),
];

type Catalog = HashMap<&'static str, HashMap<String, String>>;

fn catalog() -> &'static Catalog {
    static CATALOG: OnceLock<Catalog> = OnceLock::new();
    CATALOG.get_or_init(|| {
        LOCALES
            .iter()
            .filter_map(|(locale, text)| match serde_json::from_str(text) {
                Ok(messages) => Some((*locale, messages)),
                Err(error) => {
                    log::error!("Locale {locale} is not valid JSON: {error}");
                    None
                }
            })
            .collect()
    })
}

/// Locales the app is translated to, sorted.
#[must_use]
pub fn locales() -> Vec<&'static str> {
    let mut locales: Vec<&'static str> = LOCALES.iter().map(|(locale, _)| *locale).collect();
    locales.sort_unstable();
    locales
}

/// The locale to use: the chosen one, else the system's, matched by language when the region
/// differs, else English.
#[must_use]
pub fn resolve(chosen: &str, system: Option<&str>) -> &'static str {
    let available = locales();
    let find = |wanted: &str| -> Option<&'static str> {
        let wanted = wanted.replace('-', "_");
        let language = wanted.split('_').next().unwrap_or_default().to_ascii_lowercase();
        available
            .iter()
            .find(|locale| locale.eq_ignore_ascii_case(&wanted))
            .or_else(|| available.iter().find(|locale| locale.split('_').next().is_some_and(|l| l == language)))
            .copied()
    };
    if !chosen.is_empty() {
        if let Some(locale) = find(chosen) {
            return locale;
        }
    }
    system.and_then(find).unwrap_or("en")
}

/// The locale for the current settings.
#[must_use]
pub fn current(chosen: &str) -> &'static str {
    resolve(chosen, sys_locale::get_locale().as_deref())
}

/// A message in `locale`, falling back to English and then to the key itself.
#[must_use]
pub fn text(locale: &str, key: &str) -> String {
    let catalog = catalog();
    [locale, "en"]
        .iter()
        .filter_map(|locale| catalog.get(locale)?.get(key))
        .find(|message| !message.is_empty())
        .cloned()
        .unwrap_or_else(|| key.to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resolves_locales() {
        assert_eq!(resolve("de_DE", None), "de_DE");
        assert_eq!(resolve("", Some("de-AT")), "de_DE");
        assert_eq!(resolve("", Some("zh-TW")), "zh_TW");
        assert_eq!(resolve("", Some("xx-YY")), "en");
        assert_eq!(resolve("xx", None), "en");
        assert_eq!(resolve("", None), "en");
    }

    #[test]
    fn translates_with_fallback() {
        assert_eq!(text("de_DE", "tray.quit"), "Beenden");
        assert_eq!(text("en", "settings.translatorNames"), "settings.translatorNames");
        assert_eq!(text("en", "missing.key"), "missing.key");
        assert!(locales().contains(&"en"));
    }
}
