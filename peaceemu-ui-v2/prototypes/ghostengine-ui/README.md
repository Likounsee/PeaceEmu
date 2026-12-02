# Interface PeaceEmu avec GhostEngine

Ce frontend est désormais le point d'entrée de l'application desktop PeaceEmu.
Le binaire officiel `peaceemu` est construit depuis le manifeste
`PeaceEmu/crates/desktop/Cargo.toml`, qui pointe vers `src/main.rs` de ce dossier.

Depuis la racine du dépôt :

```sh
cargo run --manifest-path PeaceEmu/crates/desktop/Cargo.toml
cargo test --manifest-path PeaceEmu/crates/desktop/Cargo.toml --all-targets
```

L'interface lit et modifie la configuration PeaceEmu. Pour les premiers essais,
ferme toute autre instance de PeaceEmu et sauvegarde le dossier de configuration.
Pour utiliser une configuration isolée :

```sh
cargo run --manifest-path PeaceEmu/crates/desktop/Cargo.toml -- --config chemin/vers/config.conf
```

## Fonctionnalités présentes

- Fenêtre native GhostEngine redimensionnable et identité de barre des tâches Windows.
- Barre du haut, navigation alignée à droite (même bord que « Importer des jeux ») : Accueil, Bibliothèque, Systèmes, Paramètres.
- Bibliothèque regroupée par console (registre unique `src/consoles.rs`), recherche multi-mots et filtres par console.
- Import .nes, .gb, .gbc et .gba, renommage, jaquettes et informations des fichiers.
- Partie en cours (NES) : pause, états, réinitialisation, plein écran, turbo et fermeture, depuis le panneau du jeu dans la bibliothèque. Il n'y a plus de page Sessions.
- Systèmes/modules : installation, progression, désinstallation confirmée.
- Réglages : thèmes, couleurs, français/anglais (liste `i18n::LANGUAGES`), raccourcis clavier, à propos/diagnostic et mises à jour.

## Architecture actuelle et limites connues

- GhostEngine est le moteur d'interface et de présentation. Le binaire desktop utilise le
  sous-module canonique `PeaceEmu/vendor/GhostEngine`.
- Aucun rendu ni dépendance `eframe` / `egui` n'est utilisé. Les raccourcis sont représentés
  par un type `Key` propre à PeaceEmu ; la capture dépend des événements exposés par GhostEngine.
- Le backend de cette interface réutilise le contrôleur `host-app` et plusieurs modules
  de persistance et de gestion NES de l'ancienne application. Cette couche reste à consolider
  pour éviter les duplications avec les responsabilités de `host-app`.
- L'API de fenêtre actuelle de GhostEngine ne fournit pas encore le plein écran ni l'icône native.
  La capture des flèches haut/bas et des touches de fonction n'est pas encore exposée par son
  `InputState` ; les raccourcis déjà enregistrés restent conservés.
- Le chemin d'émulation vidéo/audio et la parité complète des fonctionnalités doivent encore
  être validés en exécution sur les plateformes cibles.
- La copie de GhostEngine sous `vendor/ghostengine` est conservée pour l'instant, mais le
  binaire desktop ne l'utilise plus : il dépend du sous-module canonique du dépôt.

Police Inter : SIL OFL 1.1 (https://github.com/rsms/inter).
