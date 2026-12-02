//! Traductions de l'interface GhostEngine, stockées dans des packs JSON.

use std::collections::HashMap;
use std::sync::OnceLock;

/// Langues réellement disponibles dans le menu des paramètres.
///
/// Seules les langues qui ont un pack de traduction y figurent : le menu ne
/// propose rien qui retomberait silencieusement en français. Pour en ajouter
/// une, créer son fichier JSON, l'ajouter ici et dans `Backend::new`.
pub const LANGUAGES: &[(&str, &str)] = &[("fr", "Français"), ("en", "English")];

#[derive(serde::Deserialize)]
struct Locale {
    translations: HashMap<String, String>,
    prefixes: HashMap<String, String>,
    missing_files_suffix: String,
}

const ENGLISH_JSON: &str =
    include_str!("../../../PeaceEmu/crates/desktop/assets/languages/ghostengine/en.json");

fn english_locale() -> &'static Locale {
    static LOCALE: OnceLock<Locale> = OnceLock::new();
    LOCALE.get_or_init(|| {
        serde_json::from_str(ENGLISH_JSON)
            .expect("bundled GhostEngine English locale must be valid JSON")
    })
}

/// Le français reste la langue source ; les autres langues viennent de packs JSON.
pub fn translate(english: bool, text: &str) -> &str {
    if !english {
        return text;
    }
    english_locale()
        .translations
        .get(text)
        .map(String::as_str)
        .unwrap_or(text)
}

/// Traduit les messages dynamiques sans modifier leur détail technique.
pub fn message(english: bool, text: &str) -> String {
    if !english {
        return text.to_owned();
    }
    let locale = english_locale();
    if text.ends_with("conservés dans la configuration.") {
        let count = text.split(' ').next().unwrap_or("");
        return format!("{count} {}", locale.missing_files_suffix);
    }
    for (fr, en) in &locale.prefixes {
        if let Some(rest) = text.strip_prefix(fr) {
            return if fr == "Préférences illisibles" {
                format!("{en} {rest}")
            } else {
                format!("{en}{rest}")
            };
        }
    }
    translate(true, text).to_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bundled_english_locale_is_valid_and_translates_core_labels() {
        assert_eq!(translate(true, "Accueil"), "Home");
        assert_eq!(translate(true, "Luminosité du thème"), "Theme brightness");
    }

    #[test]
    fn french_remains_the_fallback_source_language() {
        assert_eq!(translate(false, "Accueil"), "Accueil");
    }

    #[test]
    fn dynamic_messages_keep_their_technical_details() {
        assert_eq!(
            message(true, "Impossible d'enregistrer : permission denied"),
            "Could not save: permission denied"
        );
    }
}
