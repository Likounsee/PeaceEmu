# Interface PeaceEmu avec GhostEngine

Lancer : `cargo run --release` (ou double-clic sur `LANCER.bat` à la racine du zip).

L'interface lit et modifie la **vraie configuration de PeaceEmu**. Ferme PeaceEmu pendant son utilisation
et garde une copie du dossier de configuration pour les premiers essais.
Pour un essai isolé : `cargo run --release -- --config chemin/vers/config.conf`

Fichiers de PeaceEmu réutilisés tels quels : préférences, noms, jaquettes, touches, historique de validation,
gestionnaire du module NES. `eframe-shim` fournit uniquement les types de touches d'egui (aucun rendu egui).

Pas encore branché : mises à jour, langue anglaise,
touches Haut/Bas pour une nouvelle assignation.

Tests : `cargo test --release`

Police Inter : SIL OFL 1.1 (https://github.com/rsms/inter).
