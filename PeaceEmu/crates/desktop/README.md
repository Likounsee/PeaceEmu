# PeaceEmu Desktop

Le binaire desktop utilise le frontend GhostEngine situé dans `src/`.

- `main.rs` : hôte natif, boucle d'événements et entrées.
- `backend.rs` : état UI, actions, bibliothèque et commandes des modules.
- `consoles.rs` : registre central des consoles et extensions.
- `draw.rs` : canevas GhostEngine et ressources graphiques.
- `i18n.rs` : langues effectivement disponibles (français et anglais).
- `pages/` : accueil, bibliothèque, systèmes, dialogues et paramètres.
- `updates.rs` / `update.rs` : interface et service de mise à jour.

GhostEngine est consommé depuis le sous-module `../../vendor/GhostEngine/ghostengine/crates/ghostengine`.
Ses sources ne sont pas modifiées par le frontend.
