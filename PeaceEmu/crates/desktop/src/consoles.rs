//! Registre des consoles : le seul endroit à compléter pour ajouter une console.
//!
//! La bibliothèque (regroupement, filtres, ordre d'affichage) et le lancement
//! des jeux lisent ce tableau. Ajouter une console = ajouter une ligne ici ;
//! renseigner `module_id` dès qu'un module permet de la lancer.

pub struct ConsoleInfo {
    /// Nom affiché dans la bibliothèque.
    pub name: &'static str,
    /// Extensions de fichiers reconnues (en minuscules, sans point).
    pub extensions: &'static [&'static str],
    /// Identifiant du module d'émulation, `None` tant qu'aucun module n'existe.
    pub module_id: Option<&'static str>,
}

/// Ordre d'affichage : celui de ce tableau, puis « Autre ».
pub const CONSOLES: &[ConsoleInfo] = &[
    ConsoleInfo {
        name: "NES",
        extensions: &["nes"],
        module_id: Some("nes"),
    },
    ConsoleInfo {
        name: "Game Boy",
        extensions: &["gb"],
        module_id: Some("gba"),
    },
    ConsoleInfo {
        name: "Game Boy Color",
        extensions: &["gbc"],
        module_id: Some("gba"),
    },
    ConsoleInfo {
        name: "Game Boy Advance",
        extensions: &["gba", "agb"],
        module_id: Some("gba"),
    },
];

/// Nom utilisé pour les fichiers dont l'extension n'est dans aucune console.
pub const OTHER: &str = "Autre";

fn find(extension: &str) -> Option<&'static ConsoleInfo> {
    let extension = extension.to_ascii_lowercase();
    CONSOLES
        .iter()
        .find(|console| console.extensions.contains(&extension.as_str()))
}

pub fn console_of(extension: &str) -> &'static str {
    find(extension).map_or(OTHER, |console| console.name)
}

/// Position d'affichage d'une console (les inconnues passent en dernier).
pub fn rank(name: &str) -> usize {
    CONSOLES
        .iter()
        .position(|console| console.name == name)
        .unwrap_or(CONSOLES.len())
}

/// Module capable de lancer ce type de fichier, s'il existe.
pub fn module_for(extension: &str) -> Option<&'static str> {
    find(extension).and_then(|console| console.module_id)
}

/// Extensions proposées par la fenêtre d'import.
pub fn import_extensions() -> Vec<&'static str> {
    CONSOLES
        .iter()
        .flat_map(|console| console.extensions.iter().copied())
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extensions_map_to_their_console() {
        assert_eq!(console_of("NES"), "NES");
        assert_eq!(console_of("gbc"), "Game Boy Color");
        assert_eq!(console_of("AGB"), "Game Boy Advance");
        assert_eq!(console_of("zip"), OTHER);
        assert!(rank("NES") < rank("Game Boy"));
        assert!(rank(OTHER) > rank("Game Boy Advance"));
    }

    #[test]
    fn only_consoles_with_a_module_can_launch() {
        assert_eq!(module_for("nes"), Some("nes"));
        assert_eq!(module_for("gb"), Some("gba"));
        assert_eq!(module_for("gbc"), Some("gba"));
        assert_eq!(module_for("gba"), Some("gba"));
        assert_eq!(module_for("agb"), Some("gba"));
    }
}
