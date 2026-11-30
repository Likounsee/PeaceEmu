//! Toutes les pages, dans les trois styles.

use crate::backend::{Action, Backend, Page, Typing, ACCENTS, NES_ACTIONS};
use crate::draw::{rgb, rgba, Canvas, Weight, H, W};
use ghostengine::Color;
use Weight::{Bold, Medium, Regular};

const STYLES: [&str; 3] = ["Console de salon", "Launcher de bureau", "Clair et épuré"];
const NAV: [(Page, &str); 6] = [(Page::Home, "Accueil"), (Page::Library, "Bibliothèque"), (Page::Game, "Jeu"), (Page::Sessions, "Sessions"), (Page::Systems, "Systèmes"), (Page::Settings, "Paramètres")];

#[derive(Clone, Copy)]
struct Theme { card: Color, inner: Color, fg: Color, dim: Color, acc: Color, onacc: Color, x: i32, w: u32, y: i32 }

fn theme(app: &Backend) -> Theme {
    let [r, g, b] = app.accent;
    let acc = Color::rgb(r, g, b);
    let light = u32::from(r) * 3 + u32::from(g) * 6 + u32::from(b) > 1300;
    let onacc = if light { rgb(0x06150f) } else { rgb(0xffffff) };
    match app.style {
        0 => Theme { card: rgba(0xffffff, 20), inner: rgba(0xffffff, 26), fg: rgb(0xffffff), dim: rgb(0x9fb4bb), acc, onacc, x: 64, w: 1472, y: 118 },
        1 => Theme { card: rgb(0x171d25), inner: rgb(0x232c37), fg: rgb(0xf2f5f7), dim: rgb(0x8d99a8), acc, onacc, x: 280, w: 1288, y: 32 },
        _ => Theme { card: rgb(0xffffff), inner: rgb(0xe8f0ec), fg: rgb(0x10241f), dim: rgb(0x566b64), acc, onacc, x: 64, w: 1472, y: 118 },
    }
}

/// Bouton centré ; sans action, il est affiché grisé.
fn button(c: &mut Canvas, t: Theme, (x, y, w): (i32, i32, u32), label: &str, primary: bool, action: Option<Action>) {
    let (bg, mut fg) = if primary { (t.acc, t.onacc) } else { (t.inner, t.fg) };
    if action.is_none() { fg = t.dim; }
    c.bx(x, y, w, 42, 12, bg);
    let tw = c.width(label, 15.0, Medium).min(w as f32 - 12.0);
    c.text(x + ((w as f32 - tw) / 2.0) as i32, y + 27, label, 15.0, Medium, fg, w - 10);
    if let Some(action) = action { c.hit(x, y, w, 42, action); }
}

fn header(c: &mut Canvas, t: Theme, title: &str, subtitle: &str) {
    c.text(t.x, t.y + 38, title, 34.0, Bold, t.fg, t.w);
    c.text(t.x, t.y + 68, subtitle, 15.0, Regular, t.dim, t.w);
}

fn rows(c: &mut Canvas, t: Theme, x: i32, y: i32, label_width: u32, value_width: u32, items: &[(&str, String)]) {
    for (i, (label, value)) in items.iter().enumerate() {
        let yy = y + i as i32 * 34;
        c.text(x, yy, label, 15.0, Regular, t.dim, label_width);
        c.text(x + label_width as i32 + 16, yy, value, 15.0, Medium, t.fg, value_width);
    }
}

fn shell(c: &mut Canvas, app: &Backend, t: Theme) {
    match app.style {
        0 => c.gradient((0, 0, W, H), 0x0e3a4a, 0x05090f),
        1 => { c.fb.clear(rgb(0x0f1217)); c.bx(0, 0, 248, H, 0, rgb(0x151a21)); }
        _ => c.fb.clear(rgb(0xf4f7f5)),
    }
    c.logo(24, 28, 48);
    c.text(84, 60, "PeaceEmu", 24.0, Bold, t.fg, 160);
    for (i, (page, label)) in NAV.iter().enumerate() {
        let on = app.page == *page;
        if app.style == 1 {
            let y = 104 + i as i32 * 48;
            if on { c.bx(12, y, 224, 42, 10, t.inner); c.bx(12, y + 10, 4, 22, 2, t.acc); }
            c.text(36, y + 27, label, 17.0, if on { Bold } else { Medium }, if on { t.fg } else { t.dim }, 190);
            c.hit(12, y, 224, 42, Action::Go(*page));
        } else {
            button(c, t, (330 + i as i32 * 202, 34, 190), label, on, Some(Action::Go(*page)));
        }
    }
    if app.style == 1 {
        c.text(28, 430, "CONSOLES", 12.0, Bold, t.dim, 190);
        for (i, console) in app.consoles().iter().enumerate().take(6) {
            let y = 446 + i as i32 * 42;
            if app.filter == i && app.page == Page::Library { c.bx(12, y, 224, 38, 10, t.inner); }
            c.text(28, y + 25, console, 16.0, Medium, t.fg, 190);
            c.hit(12, y, 224, 38, Action::Filter(i));
        }
    }
}

fn card_game(c: &mut Canvas, app: &Backend, t: Theme, index: usize, x: i32, y: i32, w: u32, h: u32) {
    let game = &app.games[index];
    if Some(&game.path) == app.selected.as_ref() { c.bx(x - 4, y - 4, w + 8, h + 8, 15, t.acc); }
    c.cover((x, y, w, h), app.covers.get(&game.path).map(|p| p.as_path()), &game.title);
    c.text(x, y + h as i32 + 26, &game.title, 16.0, Bold, t.fg, w);
    let note = if game.available { game.console.clone() } else { format!("{} · fichier introuvable", game.console) };
    c.text(x, y + h as i32 + 46, &note, 13.0, Regular, t.dim, w);
    c.hit(x, y, w, h + 50, Action::Select(index));
}

fn home(c: &mut Canvas, app: &Backend, t: Theme) {
    let (x, w, y) = (t.x, t.w, t.y);
    let Some(game) = app.current() else {
        header(c, t, "Ta bibliothèque commence ici", "Importe une ROM .nes, .gb ou .gbc pour l'ajouter à ta collection.");
        button(c, t, (x, y + 110, 260), "Importer des jeux…", true, Some(Action::Import));
        return;
    };
    let (path, title, console) = (game.path.clone(), game.title.clone(), game.console.clone());
    c.bx(x, y, w, 340, 24, t.card);
    c.cover((x + w as i32 - 424, y + 20, 404, 300), app.covers.get(&path).map(|p| p.as_path()), &title);
    c.text(x + 40, y + 80, &console, 16.0, Medium, t.dim, w - 500);
    c.text(x + 40, y + 160, &title, if app.style == 0 { 64.0 } else { 48.0 }, Bold, t.fg, w - 500);
    button(c, t, (x + 40, y + 220, 190), "▶  Jouer", true, Some(Action::Play));
    button(c, t, (x + 244, y + 220, 220), "Ouvrir la bibliothèque", false, Some(Action::Go(Page::Library)));
    c.text(x, y + 390, &format!("{} jeu(x) · {} session(s) · module NES {}", app.games.len(), app.sessions.len(), if app.installed.is_some() { "installé" } else { "absent" }), 18.0, Medium, t.fg, w);
    let step = (w as i32 + 24) / 6;
    for (slot, index) in (0..app.games.len()).take(6).enumerate() {
        card_game(c, app, t, index, x + slot as i32 * step, y + 416, step as u32 - 24, 190);
    }
}

fn library(c: &mut Canvas, app: &mut Backend, t: Theme) {
    let (x, w, y) = (t.x, t.w, t.y);
    let visible = app.visible();
    let grid_width = w - 330;
    c.text(x, y + 38, "Bibliothèque", 34.0, Bold, t.fg, 300);
    let search = if app.typing == Typing::Search { format!("{}|", app.search) } else if app.search.is_empty() { "Rechercher un titre ou un chemin…".into() } else { app.search.clone() };
    button(c, t, (x + 280, y + 8, 360), &search, false, Some(Action::Search));
    if !app.search.is_empty() { button(c, t, (x + 648, y + 8, 90), "Effacer", false, Some(Action::ClearSearch)); }
    button(c, t, (x + w as i32 - 220, y + 8, 220), "Importer des jeux…", true, Some(Action::Import));
    for (i, console) in app.consoles().iter().enumerate().take(6) {
        button(c, t, (x + i as i32 * 158, y + 66, 146), console, app.filter == i, Some(Action::Filter(i)));
    }
    app.scroll = app.scroll.min(visible.len().div_ceil(4).saturating_sub(2));
    let step = (grid_width as i32 + 20) / 4;
    for (slot, &index) in visible.iter().skip(app.scroll * 4).take(8).enumerate() {
        card_game(c, app, t, index, x + (slot as i32 % 4) * step, y + 128 + (slot as i32 / 4) * 282, step as u32 - 20, 216);
    }
    if visible.is_empty() { c.text(x, y + 170, "Aucun jeu à afficher.", 20.0, Medium, t.dim, 600); }
    if visible.len() > 8 {
        button(c, t, (x, y + 692, 130), "▲ Précédent", false, Some(Action::Scroll(-1)));
        button(c, t, (x + 142, y + 692, 130), "▼ Suivant", false, Some(Action::Scroll(1)));
    }
    let dx = x + w as i32 - 306;
    c.bx(dx, y + 66, 306, 660, 18, t.card);
    let Some(game) = app.current() else {
        c.text(dx + 20, y + 110, "Aucun jeu sélectionné", 17.0, Medium, t.dim, 266);
        return;
    };
    c.cover((dx + 20, y + 86, 266, 200), app.covers.get(&game.path).map(|p| p.as_path()), &game.title);
    let name = if app.typing == Typing::Rename { format!("{}|", app.edit) } else { game.title.clone() };
    c.text(dx + 20, y + 322, &name, 22.0, Bold, t.fg, 266);
    let items = [("Console", game.console.clone()), ("Taille", format!("{} Kio", game.size / 1024)), ("Fichier", if game.available { "Présent".into() } else { "Introuvable".into() })];
    rows(c, t, dx + 20, y + 356, 80, 170, &items);
    c.text(dx + 20, y + 462, &game.validation, 13.0, Regular, t.dim, 266);
    c.text(dx + 20, y + 484, &game.path.to_string_lossy(), 12.0, Regular, t.dim, 266);
    button(c, t, (dx + 20, y + 500, 266), "▶  Lancer", true, Some(Action::Play));
    button(c, t, (dx + 20, y + 552, 128), if app.typing == Typing::Rename { "Entrée = OK" } else { "Renommer" }, false, Some(Action::Rename));
    button(c, t, (dx + 158, y + 552, 128), "Jaquette…", false, Some(Action::Cover));
    button(c, t, (dx + 20, y + 604, 266), if app.confirm_remove { "Cliquer pour confirmer" } else { "Retirer de la bibliothèque" }, false, Some(Action::Remove));
}

/// Cartes de sessions (processus du module NES réellement lancés).
fn session_list(c: &mut Canvas, app: &Backend, t: Theme) {
    let (x, w, y) = (t.x, t.w, t.y);
    if app.sessions.is_empty() {
        c.bx(x, y + 96, w, 220, 18, t.card);
        c.text(x + 36, y + 170, "Aucune session ouverte", 28.0, Bold, t.fg, w - 70);
        c.text(x + 36, y + 206, "Lance un jeu depuis la bibliothèque.", 16.0, Regular, t.dim, w - 70);
        button(c, t, (x + 36, y + 232, 240), "Ouvrir la bibliothèque", true, Some(Action::Go(Page::Library)));
        return;
    }
    for (i, session) in app.sessions.iter().enumerate().take(4) {
        let yy = y + 96 + i as i32 * 150;
        c.bx(x, yy, w, 136, 18, t.card);
        c.text(x + 24, yy + 40, &app.title_of(&session.path), 22.0, Bold, t.fg, w - 300);
        c.text(x + 24, yy + 64, if session.paused { "En pause" } else { "En cours" }, 15.0, Medium, t.dim, 200);
        let commands = [(if session.paused { "Reprendre" } else { "Pause" }, if session.paused { "RESUME" } else { "PAUSE" }), ("Sauver l'état", "SAVE_STATE"), ("Charger l'état", "LOAD_STATE"), ("Réinitialiser", "RESET"), ("Arrêter", "QUIT")];
        for (n, (label, command)) in commands.into_iter().enumerate() {
            button(c, t, (x + 24 + n as i32 * 172, yy + 80, 160), label, n == 0, Some(Action::Session(i, command)));
        }
    }
    if app.sessions.len() > 4 { c.text(x, y + 720, "Seules les 4 premières sessions sont affichées.", 14.0, Regular, t.dim, w); }
}

fn game_page(c: &mut Canvas, app: &Backend, t: Theme) {
    header(c, t, "Jeu", "L'image du jeu s'affiche dans la fenêtre du module NES.");
    button(c, t, (t.x + t.w as i32 - 220, t.y + 14, 220), "Gérer les sessions", false, Some(Action::Go(Page::Sessions)));
    session_list(c, app, t);
}

fn sessions(c: &mut Canvas, app: &Backend, t: Theme) {
    header(c, t, "Gestionnaire de sessions", "Jeux actuellement ouverts dans le module NES.");
    if !app.sessions.is_empty() { button(c, t, (t.x + t.w as i32 - 180, t.y + 14, 180), "Tout fermer", false, Some(Action::CloseAll)); }
    session_list(c, app, t);
}

fn systems(c: &mut Canvas, app: &Backend, t: Theme) {
    let (x, w, y) = (t.x, t.w, t.y);
    header(c, t, "Systèmes et modules", "Installe un module pour ajouter sa console.");
    c.bx(x, y + 96, w, 220, 18, t.card);
    c.text(x + 28, y + 142, "PeaceEmu NES", 24.0, Bold, t.fg, 500);
    let status = match &app.installed {
        Some(path) => format!("Installé · {}", path.display()),
        None if crate::nes_module_manager::available_module_ids().is_empty() => "Non disponible sur cette plateforme (module Windows 64 bits)".into(),
        None => "Non installé".into(),
    };
    c.text(x + 28, y + 176, &status, 15.0, Regular, t.dim, w - 60);
    let can_install = app.installed.is_none() && !crate::nes_module_manager::available_module_ids().is_empty();
    if let Some(label) = app.job_label() {
        button(c, t, (x + 28, y + 212, 240), label, false, None);
    } else if app.installed.is_some() {
        button(c, t, (x + 28, y + 212, 280), if app.confirm_uninstall { "Cliquer pour confirmer" } else { "Désinstaller" }, false, Some(Action::Uninstall));
    } else {
        button(c, t, (x + 28, y + 212, 240), "Installer", can_install, can_install.then_some(Action::Install));
    }
}

fn settings(c: &mut Canvas, app: &mut Backend, t: Theme) {
    let (x, w, y) = (t.x, t.w, t.y);
    header(c, t, "Paramètres", "Enregistrés dans la configuration de PeaceEmu.");
    for (i, label) in ["Apparence", "Commandes", "Application"].iter().enumerate() {
        button(c, t, (x + i as i32 * 176, y + 90, 164), label, app.tab == i, Some(Action::Tab(i)));
    }
    let top = y + 160;
    c.bx(x, top, w, 520, 18, t.card);
    match app.tab {
        0 => {
            c.text(x + 28, top + 44, "Style de l'interface", 20.0, Bold, t.fg, 400);
            for (i, name) in STYLES.iter().enumerate() { button(c, t, (x + 28 + i as i32 * 296, top + 66, 280), name, app.style == i, Some(Action::Style(i))); }
            c.text(x + 28, top + 166, "Couleur d'accentuation", 17.0, Medium, t.fg, 300);
            for (i, [r, g, b]) in ACCENTS.into_iter().enumerate() {
                let cx = x + 28 + i as i32 * 60;
                if app.accent == [r, g, b] { c.bx(cx - 4, top + 182, 52, 52, 26, t.fg); }
                c.bx(cx, top + 186, 44, 44, 22, Color::rgb(r, g, b));
                c.hit(cx, top + 186, 44, 44, Action::Accent(i));
            }
            c.text(x + 28, top + 286, "Thème (clair = style épuré, sombre = bureau)", 17.0, Medium, t.fg, 500);
            button(c, t, (x + 28, top + 306, 130), "Clair", !app.dark, Some(Action::Dark(false)));
            button(c, t, (x + 170, top + 306, 130), "Sombre", app.dark, Some(Action::Dark(true)));
            c.text(x + 28, top + 410, "Langue : cette interface est en français uniquement pour l'instant.", 15.0, Regular, t.dim, w - 60);
        }
        1 => {
            c.text(x + 28, top + 44, "Manette NES — Joueur 1", 20.0, Bold, t.fg, 500);
            c.text(x + 28, top + 72, "Clique une touche puis appuie : lettres, chiffres, Entrée, Espace, Retour, ← ou →. Échap annule.", 15.0, Regular, t.dim, w - 60);
            const LABELS: [&str; 8] = ["Haut", "Bas", "Gauche", "Droite", "A", "B", "Start", "Select"];
            for (i, action) in NES_ACTIONS.into_iter().enumerate() {
                let (cx, cy) = (x + 28 + (i as i32 / 4) * 440, top + 100 + (i as i32 % 4) * 56);
                c.text(cx, cy + 27, LABELS[i], 16.0, Medium, t.fg, 110);
                let capturing = app.capture == Some(action);
                let key = if capturing { "Appuie sur une touche…".to_owned() } else { app.key_label(action) };
                button(c, t, (cx + 130, cy, 240), &key, capturing, Some(Action::Capture(action)));
            }
            button(c, t, (x + 28, top + 346, 190), "Réinitialiser", false, Some(Action::ResetKeys));
            button(c, t, (x + 28, top + 420, 260), &format!("Vitesse turbo : {:.1}×", app.turbo_speed), false, Some(Action::TurboSpeed));
            button(c, t, (x + 300, top + 420, 300), if app.turbo_mute { "Son coupé en turbo : oui" } else { "Son coupé en turbo : non" }, false, Some(Action::TurboMute));
        }
        _ => {
            c.text(x + 28, top + 44, "Application", 20.0, Bold, t.fg, 400);
            let items = [("Version", env!("CARGO_PKG_VERSION").to_owned()), ("Plateforme", format!("{} / {}", std::env::consts::OS, std::env::consts::ARCH)), ("Jeux dans la bibliothèque", app.games.len().to_string()), ("Sessions ouvertes", app.sessions.len().to_string()), ("Module NES", if app.installed.is_some() { "Installé".into() } else { "Absent".into() })];
            rows(c, t, x + 28, top + 90, 240, 700, &items);
            c.text(x + 28, top + 300, "La recherche de mises à jour n'est pas encore branchée dans cette interface.", 15.0, Regular, t.dim, w - 60);
            button(c, t, (x + 28, top + 330, 240), "Copier le diagnostic", true, Some(Action::CopyDiagnostics));
        }
    }
}

pub fn render(c: &mut Canvas, app: &mut Backend) {
    c.hits.clear();
    let t = theme(app);
    shell(c, app, t);
    match app.page {
        Page::Home => home(c, app, t),
        Page::Library => library(c, app, t),
        Page::Game => game_page(c, app, t),
        Page::Sessions => sessions(c, app, t),
        Page::Systems => systems(c, app, t),
        Page::Settings => settings(c, app, t),
    }
    if !app.message.is_empty() {
        c.bx(t.x, H as i32 - 44, t.w, 34, 10, t.inner);
        c.text(t.x + 14, H as i32 - 22, &app.message, 14.0, Medium, t.fg, t.w - 28);
    }
}
