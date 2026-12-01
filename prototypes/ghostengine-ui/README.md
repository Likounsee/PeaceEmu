# Interface PeaceEmu avec GhostEngine

Lancer : `cargo run --release` (ou double-clic sur `LANCER.bat` à la racine du zip).

L'interface lit et modifie la **vraie configuration de PeaceEmu**. Ferme PeaceEmu pendant son utilisation
et garde une copie du dossier de configuration pour les premiers essais.
Pour un essai isolé : `cargo run --release -- --config chemin/vers/config.conf`

Fichiers de PeaceEmu réutilisés tels quels : préférences, noms, jaquettes, touches, historique de validation,
gestionnaire du module NES. `eframe-shim` fournit uniquement les types de touches d'egui (aucun rendu egui).

## Fonctions (reprises de l'interface egui)
- Démarrage en plein écran, F11 / Alt+Entrée, icône, identité de barre des tâches Windows, `--help` et `--version`.
- Accueil (compteurs, jeux récents, état du projet).
- Bibliothèque : import .nes .gb .gbc .gba avec les mêmes contrôles et le résumé des refus, recherche à plusieurs mots,
  filtre par console, double clic pour lancer, renommer, nom d'origine, jaquettes, retrait, informations du fichier.
- Sessions NES : pause, états, réinitialisation, plein écran du jeu, curseur turbo 0,5× à 4×, coupure du son, fermeture,
  relance, diagnostic, PID.
- Systèmes : onglets fabricants, installation / mise à jour avec barre de progression, désinstallation confirmée.
- Réglages : 6 couleurs et couleur #RRVVBB, clair/sombre, français/anglais, manette dessinée, capture de toutes les
  touches (dont Haut, Bas, F1-F12, Ctrl, Alt, Maj, Windows), à propos, diagnostic, mises à jour officielles.
- En plus : 3 styles d'interface au choix.

## Différences restantes
- La couleur personnalisée se saisit en #RRVVBB (pas de palette graphique).
- L'ancien code d'émulation dans la fenêtre n'est pas repris : l'application egui n'enregistre aucun cœur
  (`CoreRegistry` reste vide), il n'est donc jamais utilisable.
- Les réglages sont aussi enregistrés automatiquement.
- Certains détails d'erreurs techniques peuvent rester en français en mode anglais.
- L'installateur de mise à jour installe l'application PeaceEmu officielle publiée, pas cette interface.

## GhostEngine
`vendor/ghostengine` est une copie de GhostEngine (commit 7f7e148) légèrement modifiée : plein écran,
F11 / Alt+Entrée, icône, touches Haut, Bas, Inser et F1-F12.

**Non compilé ni testé sous Windows.**

Tests : `cargo test --release`

Police Inter : SIL OFL 1.1 (https://github.com/rsms/inter).
