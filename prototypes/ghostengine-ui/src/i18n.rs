//! Anglais : traduction des textes fixes de l'interface (le français est la source).

use std::collections::HashMap;
use std::sync::OnceLock;

const TABLE: &[(&str, &str)] = &[
    ("Module NES installé.", "NES module installed."), ("Module NES désinstallé.", "NES module uninstalled."),
    ("Aucun dossier de configuration : rien ne sera enregistré.", "No configuration folder: nothing will be saved."),
    ("Préférences non enregistrées (configuration indisponible ou illisible).", "Preferences not saved (configuration unavailable or unreadable)."),
    ("Jeu retiré de la bibliothèque (le fichier est conservé).", "Game removed from the library (the file is kept)."),
    ("Jaquette enregistrée.", "Cover saved."), ("Sélectionne d'abord un jeu.", "Select a game first."),
    ("Aucun cœur disponible pour ce format : seul le module NES existe.", "No core for this format: only the NES module exists."),
    ("Fichier introuvable.", "File not found."), ("Ce jeu est déjà ouvert.", "This game is already open."),
    ("Installe d'abord le module NES.", "Install the NES module first."),
    ("Canal de communication avec le module indisponible.", "Communication channel with the module unavailable."),
    ("Module NES démarré.", "NES module started."), ("Installation du module NES…", "Installing the NES module…"),
    ("Ferme les jeux avant de désinstaller le module.", "Close games before uninstalling the module."),
    ("La tâche s'est interrompue.", "The task was interrupted."), ("Cette touche n'est pas prise en charge.", "This key is not supported."),
    ("Touches enregistrées.", "Keys saved."),
    ("Accueil", "Home"), ("Bibliothèque", "Library"), ("Jeu", "Game"), ("Systèmes", "Systems"), ("Paramètres", "Settings"),
    ("Toutes", "All"), ("Autre", "Other"), ("CONSOLES", "CONSOLES"),
    ("Console de salon", "Living-room console"), ("Launcher de bureau", "Desktop launcher"), ("Clair et épuré", "Light and clean"),
    ("Ta bibliothèque commence ici", "Your library starts here"),
    ("Importe une ROM .nes, .gb ou .gbc pour l'ajouter à ta collection.", "Import a .nes, .gb or .gbc ROM to add it to your collection."),
    ("Importer des jeux…", "Import games…"), ("▶  Jouer", "▶  Play"), ("▶  Lancer", "▶  Launch"), ("Ouvrir la bibliothèque", "Open library"),
    ("Rechercher un titre ou un chemin…", "Search a title or path…"), ("Effacer", "Clear"), ("▲ Précédent", "▲ Previous"), ("▼ Suivant", "▼ Next"),
    ("Aucun jeu à afficher.", "No games to show."), ("Aucun jeu sélectionné", "No game selected"),
    ("Taille", "Size"), ("Fichier", "File"), ("Présent", "Present"), ("Introuvable", "Missing"),
    ("En attente jusqu'au lancement", "Pending until launch"), ("Acceptée au dernier lancement", "Accepted at last launch"),
    ("Renommer", "Rename"), ("Entrée = OK", "Enter = OK"), ("Nom d'origine", "Original name"), ("Jaquette…", "Cover…"), ("Retirer jaquette", "Remove cover"),
    ("Retirer de la bibliothèque", "Remove from library"), ("Cliquer pour confirmer", "Click to confirm"),
    ("Aucune session ouverte", "No open session"), ("Lance un jeu depuis la bibliothèque.", "Launch a game from the library."),
    ("En cours", "Running"), ("En pause", "Paused"), ("Arrêtée", "Stopped"), ("Pause", "Pause"), ("Reprendre", "Resume"),
    ("Sauver l'état", "Save state"), ("Charger l'état", "Load state"), ("Réinitialiser", "Reset"), ("Arrêter", "Stop"),
    ("Plein écran", "Fullscreen"), ("Turbo", "Turbo"), ("Relancer", "Relaunch"), ("Retirer de la liste", "Remove from list"), ("Diagnostic", "Diagnostics"),
    ("L'image du jeu s'affiche dans la fenêtre du module NES.", "The game picture is shown in the NES module window."),
    ("Gérer les sessions", "Manage sessions"), ("Gestionnaire de sessions", "Session manager"),
    ("Jeux lancés avec le module NES.", "Games launched with the NES module."), ("Tout fermer", "Close all"),
    ("Systèmes et modules", "Systems and modules"), ("Installe un module pour ajouter sa console.", "Install a module to add its console."),
    ("Non disponible sur cette plateforme (module Windows 64 bits)", "Not available on this platform (64-bit Windows module)"),
    ("Non installé", "Not installed"), ("Installer", "Install"), ("Désinstaller", "Uninstall"), ("Installation…", "Installing…"), ("Désinstallation…", "Uninstalling…"),
    ("Seuls les fichiers du module sont supprimés ; jeux, sauvegardes et paramètres sont conservés.", "Only module files are removed; games, saves and settings are kept."),
    ("Enregistrés dans la configuration de PeaceEmu.", "Saved in the PeaceEmu configuration."),
    ("Apparence", "Appearance"), ("Commandes", "Controls"), ("Application", "Application"), ("Mises à jour", "Updates"),
    ("Style de l'interface", "Interface style"), ("Couleur d'accentuation", "Accent color"),
    ("Thème (clair = style épuré, sombre = bureau)", "Theme (light = clean style, dark = desktop)"), ("Clair", "Light"), ("Sombre", "Dark"),
    ("Langue", "Language"), ("Rétablir les valeurs par défaut", "Restore defaults"),
    ("Manette NES — Joueur 1", "NES controller — Player 1"),
    ("Clique une touche puis appuie : lettres, chiffres, Entrée, Espace, Retour, ← ou →. Échap annule.", "Click a key, then press: letters, digits, Enter, Space, Backspace, ← or →. Esc cancels."),
    ("Haut", "Up"), ("Bas", "Down"), ("Gauche", "Left"), ("Droite", "Right"), ("Appuie sur une touche…", "Press a key…"),
    ("Son coupé en turbo : oui", "Mute audio in turbo: yes"), ("Son coupé en turbo : non", "Mute audio in turbo: no"),
    ("Version", "Version"), ("Plateforme", "Platform"), ("Jeux dans la bibliothèque", "Games in library"), ("Sessions ouvertes", "Open sessions"),
    ("Module NES", "NES module"), ("Installé", "Installed"), ("Absent", "Not installed"), ("Copier le diagnostic", "Copy diagnostics"),
    ("Rechercher des mises à jour", "Check for updates"), ("Télécharger et vérifier", "Download and verify"), ("Installer la mise à jour", "Install update"),
    ("Copier le lien des notes", "Copy release notes link"), ("Plus tard", "Later"), ("Voir", "View"),
];

pub fn translate(english: bool, text: &str) -> &str {
    if !english {
        return text;
    }
    static TRANSLATIONS: OnceLock<HashMap<&'static str, &'static str>> = OnceLock::new();
    let translations = TRANSLATIONS.get_or_init(|| TABLE.iter().copied().collect());
    translations.get(text).copied().unwrap_or(text)
}

/// Messages composés : seul le début est traduit, le détail technique reste tel quel.
pub fn message(english: bool, text: &str) -> String {
    const PREFIXES: &[(&str, &str)] = &[
        (
            "Préférences illisibles",
            "Unreadable preferences, they will not be modified",
        ),
        ("Impossible d'enregistrer : ", "Could not save: "),
        ("Style non enregistré : ", "Style not saved: "),
        (
            "Commande non envoyée au module : ",
            "Command not sent to the module: ",
        ),
        ("Nom non rétabli : ", "Name not restored: "),
        ("Jaquette non retirée : ", "Cover not removed: "),
        ("Historique non enregistré : ", "History not saved: "),
        (
            "Impossible de démarrer le module NES : ",
            "Could not start the NES module: ",
        ),
        (
            "Réglage non transmis au module : ",
            "Setting not sent to the module: ",
        ),
        ("Le module NES s'est arrêté : ", "The NES module stopped: "),
        ("Échec : ", "Failed: "),
        ("Nom non enregistré : ", "Name not saved: "),
        ("Touches non enregistrées : ", "Keys not saved: "),
        ("Module NES : ", "NES module: "),
    ];
    if !english {
        return text.to_owned();
    }
    if text.ends_with("conservés dans la configuration.") {
        let count = text.split(' ').next().unwrap_or("");
        return format!("{count} missing or invalid file(s), kept in the configuration.");
    }
    for (fr, en) in PREFIXES {
        if let Some(rest) = text.strip_prefix(fr) {
            return if *fr == "Préférences illisibles" {
                format!("{en} {rest}")
            } else {
                format!("{en}{rest}")
            };
        }
    }
    translate(true, text).to_owned()
}
