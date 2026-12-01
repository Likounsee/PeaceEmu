//! Toutes les pages, dans les deux dispositions et les deux modes de luminosité.

use crate::backend::{Action, Backend, Page, Typing, NES_ACTIONS};
use crate::draw::{rgb, rgba, Canvas, Weight, H};
use crate::pages_extra::*;
use ghostengine::Color;
use Weight::{Bold, Medium, Regular};

pub fn l<'a>(app: &Backend, fr: &'a str, en: &'a str) -> &'a str {
    if app.english() {
        en
    } else {
        fr
    }
}

pub const STYLES: [&str; 2] = ["Console de salon", "Launcher de bureau"];
const NAV: [(Page, &str); 6] = [
    (Page::Home, "Accueil"),
    (Page::Library, "Bibliothèque"),
    (Page::Game, "Jeu"),
    (Page::Sessions, "Sessions"),
    (Page::Systems, "Systèmes"),
    (Page::Settings, "Paramètres"),
];

#[derive(Clone, Copy)]
pub struct Theme {
    pub card: Color,
    pub inner: Color,
    pub fg: Color,
    pub dim: Color,
    pub acc: Color,
    pub onacc: Color,
    pub x: i32,
    pub w: u32,
    pub y: i32,
}

fn theme(app: &Backend) -> Theme {
    let [r, g, b] = app.accent;
    let acc = Color::rgb(r, g, b);
    let light = u32::from(r) * 3 + u32::from(g) * 6 + u32::from(b) > 1300;
    let onacc = if light { rgb(0x06150f) } else { rgb(0xffffff) };
    match app.style {
        0 if app.dark => Theme {
            card: rgba(0xffffff, 20),
            inner: rgba(0xffffff, 26),
            fg: rgb(0xffffff),
            dim: rgb(0x9fb4bb),
            acc,
            onacc,
            x: 64,
            w: 1472,
            y: 118,
        },
        0 => Theme {
            card: rgb(0xffffff),
            inner: rgb(0xe4ece8),
            fg: rgb(0x10241f),
            dim: rgb(0x566b64),
            acc,
            onacc,
            x: 64,
            w: 1472,
            y: 118,
        },
        _ if app.dark => Theme {
            card: rgb(0x171d25),
            inner: rgb(0x232c37),
            fg: rgb(0xf2f5f7),
            dim: rgb(0x8d99a8),
            acc,
            onacc,
            x: 280,
            w: 1288,
            y: 32,
        },
        _ => Theme {
            card: rgb(0xffffff),
            inner: rgb(0xe7edf1),
            fg: rgb(0x17212b),
            dim: rgb(0x657482),
            acc,
            onacc,
            x: 280,
            w: 1288,
            y: 32,
        },
    }
}

/// Bouton centré ; sans action, il est affiché grisé.
pub fn button(
    c: &mut Canvas,
    t: Theme,
    (x, y, w): (i32, i32, u32),
    label: &str,
    primary: bool,
    action: Option<Action>,
) {
    let (bg, mut fg) = if primary {
        (t.acc, t.onacc)
    } else {
        (t.inner, t.fg)
    };
    if action.is_none() {
        fg = t.dim;
    }
    c.bx(x, y, w, 42, 12, bg);
    let tw = c
        .width(crate::i18n::translate(c.english, label), 15.0, Medium)
        .min(w as f32 - 12.0);
    c.text(
        x + ((w as f32 - tw) / 2.0) as i32,
        y + 27,
        label,
        15.0,
        Medium,
        fg,
        w - 10,
    );
    if let Some(action) = action {
        c.hit(x, y, w, 42, action);
    }
}

pub fn header(c: &mut Canvas, t: Theme, title: &str, subtitle: &str) {
    c.text(t.x, t.y + 38, title, 34.0, Bold, t.fg, t.w);
    c.text(t.x, t.y + 68, subtitle, 15.0, Regular, t.dim, t.w);
}

pub fn rows(
    c: &mut Canvas,
    t: Theme,
    x: i32,
    y: i32,
    label_width: u32,
    value_width: u32,
    items: &[(&str, String)],
) {
    for (i, (label, value)) in items.iter().enumerate() {
        let yy = y + i as i32 * 34;
        c.text(x, yy, label, 15.0, Regular, t.dim, label_width);
        c.text(
            x + label_width as i32 + 16,
            yy,
            value,
            15.0,
            Medium,
            t.fg,
            value_width,
        );
    }
}

fn shell(c: &mut Canvas, app: &Backend, t: Theme) {
    match (app.style, app.dark) {
        (0, true) => c.gradient_cached((0, true), 0x0e3a4a, 0x05090f),
        (0, false) => c.gradient_cached((0, false), 0xe7f0ed, 0xf4f7f5),
        (_, true) => {
            c.fb.clear(rgb(0x0f1217));
            c.bx(0, 0, 248, H, 0, rgb(0x151a21));
        }
        (_, false) => {
            c.fb.clear(rgb(0xf4f6f8));
            c.bx(0, 0, 248, H, 0, rgb(0xe7edf1));
        }
    }
    c.logo(24, 28, 48);
    c.text(84, 60, "PeaceEmu", 24.0, Bold, t.fg, 160);
    for (i, (page, label)) in NAV.iter().enumerate() {
        let on = app.page == *page;
        if app.style == 1 {
            let y = 104 + i as i32 * 48;
            if on {
                c.bx(12, y, 224, 42, 10, t.inner);
                c.bx(12, y + 10, 4, 22, 2, t.acc);
            }
            c.text(
                36,
                y + 27,
                label,
                17.0,
                if on { Bold } else { Medium },
                if on { t.fg } else { t.dim },
                190,
            );
            c.hit(12, y, 224, 42, Action::Go(*page));
        } else {
            button(
                c,
                t,
                (330 + i as i32 * 202, 34, 190),
                label,
                on,
                Some(Action::Go(*page)),
            );
        }
    }
    if app.style == 1 {
        c.text(28, 430, "CONSOLES", 12.0, Bold, t.dim, 190);
        for (i, console) in app.consoles().iter().enumerate().take(6) {
            let y = 446 + i as i32 * 42;
            if app.filter == i && app.page == Page::Library {
                c.bx(12, y, 224, 38, 10, t.inner);
            }
            c.text(28, y + 25, console, 16.0, Medium, t.fg, 190);
            c.hit(12, y, 224, 38, Action::Filter(i));
        }
    }
}

#[allow(clippy::too_many_arguments)]
pub fn card_game(
    c: &mut Canvas,
    app: &Backend,
    t: Theme,
    index: usize,
    x: i32,
    y: i32,
    w: u32,
    h: u32,
) {
    let game = &app.games[index];
    if Some(&game.path) == app.selected.as_ref() {
        c.bx(x - 4, y - 4, w + 8, h + 8, 15, t.acc);
    }
    c.cover(
        (x, y, w, h),
        app.covers.get(&game.path).map(|p| p.as_path()),
        &game.title,
    );
    c.text(x, y + h as i32 + 26, &game.title, 16.0, Bold, t.fg, w);
    let note = if game.available {
        game.console.clone()
    } else {
        format!(
            "{} · {}",
            game.console,
            l(app, "fichier introuvable", "file missing")
        )
    };
    c.text(x, y + h as i32 + 46, &note, 13.0, Regular, t.dim, w);
    c.hit(x, y, w, h + 50, Action::Select(index));
}

fn library(c: &mut Canvas, app: &mut Backend, t: Theme) {
    let (x, w, y) = (t.x, t.w, t.y);
    let visible = app.visible();
    let grid_width = w - 330;
    c.text(x, y + 38, "Bibliothèque", 34.0, Bold, t.fg, 300);
    let search = if app.typing == Typing::Search {
        format!("{}|", app.search)
    } else if app.search.is_empty() {
        "Rechercher un titre ou un chemin…".into()
    } else {
        app.search.clone()
    };
    button(
        c,
        t,
        (x + 280, y + 8, 360),
        &search,
        false,
        Some(Action::Search),
    );
    if !app.search.is_empty() {
        button(
            c,
            t,
            (x + 648, y + 8, 90),
            "Effacer",
            false,
            Some(Action::ClearSearch),
        );
    }
    button(
        c,
        t,
        (x + w as i32 - 220, y + 8, 220),
        "Importer des jeux…",
        true,
        Some(Action::Import),
    );
    for (i, console) in app.consoles().iter().enumerate().take(6) {
        button(
            c,
            t,
            (x + i as i32 * 158, y + 66, 146),
            console,
            app.filter == i,
            Some(Action::Filter(i)),
        );
    }
    app.scroll = app.scroll.min(visible.len().div_ceil(4).saturating_sub(2));
    let step = (grid_width as i32 + 20) / 4;
    for (slot, &index) in visible.iter().skip(app.scroll * 4).take(8).enumerate() {
        card_game(
            c,
            app,
            t,
            index,
            x + (slot as i32 % 4) * step,
            y + 128 + (slot as i32 / 4) * 282,
            step as u32 - 20,
            216,
        );
    }
    if visible.is_empty() {
        c.text(
            x,
            y + 170,
            "Aucun jeu à afficher.",
            20.0,
            Medium,
            t.dim,
            600,
        );
    }
    if visible.len() > 8 {
        button(
            c,
            t,
            (x, y + 692, 130),
            "▲ Précédent",
            false,
            Some(Action::Scroll(-1)),
        );
        button(
            c,
            t,
            (x + 142, y + 692, 130),
            "▼ Suivant",
            false,
            Some(Action::Scroll(1)),
        );
    }
    detail_panel(c, app, t);
}

fn game_page(c: &mut Canvas, app: &Backend, t: Theme) {
    header(
        c,
        t,
        "Jeu",
        "L'image du jeu s'affiche dans la fenêtre du module NES.",
    );
    button(
        c,
        t,
        (t.x + t.w as i32 - 220, t.y + 14, 220),
        "Gérer les sessions",
        false,
        Some(Action::Go(Page::Sessions)),
    );
    session_list(c, app, t);
}

fn sessions(c: &mut Canvas, app: &Backend, t: Theme) {
    header(
        c,
        t,
        "Gestionnaire de sessions",
        "Jeux lancés avec le module NES.",
    );
    if app.running() > 0 {
        button(
            c,
            t,
            (t.x + t.w as i32 - 180, t.y + 14, 180),
            "Tout fermer",
            false,
            Some(Action::CloseAll),
        );
    }
    session_list(c, app, t);
}

fn settings(c: &mut Canvas, app: &mut Backend, t: Theme) {
    let (x, w, y) = (t.x, t.w, t.y);
    header(
        c,
        t,
        "Paramètres",
        "Enregistrés dans la configuration de PeaceEmu.",
    );
    for (i, label) in ["Apparence", "Commandes", "Application", "Mises à jour"]
        .iter()
        .enumerate()
    {
        button(
            c,
            t,
            (x + i as i32 * 176, y + 90, 164),
            label,
            app.tab == i,
            Some(Action::Tab(i)),
        );
    }
    let top = y + 160;
    c.bx(x, top, w, 520, 18, t.card);
    match app.tab {
        0 => appearance_tab(c, app, t, x, top),
        1 => {
            c.text(
                x + 28,
                top + 44,
                "Manette NES — Joueur 1",
                20.0,
                Bold,
                t.fg,
                500,
            );
            c.text(x + 28, top + 72, "Clique une touche puis appuie sur la nouvelle. Échap annule. Si elle est déjà prise, les deux actions échangent.", 15.0, Regular, t.dim, w - 60);
            controller(c, app, t, x + 28, top + 96);
            const LABELS: [&str; 8] = [
                "Haut", "Bas", "Gauche", "Droite", "A", "B", "Start", "Select",
            ];
            for (i, action) in NES_ACTIONS.into_iter().enumerate() {
                let (cx, cy) = (
                    x + 616 + (i as i32 / 4) * 312,
                    top + 108 + (i as i32 % 4) * 56,
                );
                c.text(cx, cy + 27, LABELS[i], 16.0, Medium, t.fg, 90);
                let capturing = app.capture == Some(action);
                let key = if capturing {
                    "Appuie sur une touche…".to_owned()
                } else {
                    app.key_label(action)
                };
                button(
                    c,
                    t,
                    (cx + 80, cy, 210),
                    &key,
                    capturing,
                    Some(Action::Capture(action)),
                );
            }
            button(
                c,
                t,
                (x + 28, top + 346, 190),
                "Réinitialiser",
                false,
                Some(Action::ResetKeys),
            );
            if app.capture.is_some() {
                button(
                    c,
                    t,
                    (x + 230, top + 346, 160),
                    "Annuler",
                    false,
                    Some(Action::CancelCapture),
                );
            }
            if app.installed.is_none() {
                c.text(
                    x + 28,
                    top + 440,
                    l(
                        app,
                        "Module NES non installé : installe-le depuis la page Systèmes.",
                        "NES module not installed: install it from the Systems page.",
                    ),
                    15.0,
                    Medium,
                    t.dim,
                    w - 60,
                );
            }
        }
        2 => application_tab(c, app, t, x, top, w),
        _ => updates_tab(c, app, t, x, top, w),
    }
}

/// Manette NES : la touche assignée est écrite sur chaque bouton, cliquable.
fn controller(c: &mut Canvas, app: &Backend, t: Theme, x: i32, y: i32) {
    c.bx(x, y, 580, 240, 22, rgb(0xd9dbe0));
    c.bx(x + 18, y + 44, 544, 178, 12, rgb(0x1a1b1f));
    let key = |c: &mut Canvas,
               action: usize,
               bx: i32,
               by: i32,
               w: u32,
               h: u32,
               radius: u32,
               color: u32| {
        let selected = app.capture == Some(action);
        c.bx(
            bx,
            by,
            w,
            h,
            radius,
            if selected { t.acc } else { rgb(color) },
        );
        let label = app.key_label(action);
        let tw = c.width(&label, 13.0, Bold).min(w as f32);
        c.text(
            bx + ((w as f32 - tw) / 2.0) as i32,
            by + h as i32 / 2 + 5,
            &label,
            13.0,
            Bold,
            if selected { t.onacc } else { rgb(0xffffff) },
            w,
        );
        c.hit(bx, by, w, h, Action::Capture(action));
    };
    key(c, 0, x + 98, y + 66, 52, 48, 6, 0x42454d);
    key(c, 1, x + 98, y + 162, 52, 48, 6, 0x42454d);
    key(c, 2, x + 44, y + 114, 54, 48, 6, 0x42454d);
    key(c, 3, x + 150, y + 114, 54, 48, 6, 0x42454d);
    key(c, 9, x + 222, y + 146, 76, 34, 17, 0x5b5e66);
    key(c, 8, x + 308, y + 146, 76, 34, 17, 0x5b5e66);
    key(c, 5, x + 400, y + 128, 70, 70, 35, 0xbe3e48);
    key(c, 4, x + 482, y + 128, 70, 70, 35, 0xbe3e48);
    c.text(x + 232, y + 202, "SELECT", 12.0, Bold, rgb(0xd0545e), 80);
    c.text(x + 322, y + 202, "START", 12.0, Bold, rgb(0xd0545e), 80);
    c.text(x + 430, y + 216, "B", 14.0, Bold, rgb(0xd0545e), 20);
    c.text(x + 512, y + 216, "A", 14.0, Bold, rgb(0xd0545e), 20);
}

fn updates_tab(c: &mut Canvas, app: &Backend, t: Theme, x: i32, top: i32, w: u32) {
    let u = &app.updates;
    c.text(x + 28, top + 44, "Mises à jour", 20.0, Bold, t.fg, 400);
    let status = if app.english() {
        &u.status.1
    } else {
        &u.status.0
    };
    c.text(x + 28, top + 84, status, 16.0, Medium, t.fg, w - 60);
    let version = u
        .manifest
        .as_ref()
        .map_or("—".to_owned(), |m| m.version.clone());
    rows(
        c,
        t,
        x + 28,
        top + 130,
        240,
        500,
        &[
            (
                l(app, "Version installée", "Installed version"),
                env!("CARGO_PKG_VERSION").to_owned(),
            ),
            (l(app, "Version officielle", "Official version"), version),
        ],
    );
    button(
        c,
        t,
        (x + 28, top + 220, 300),
        "Rechercher des mises à jour",
        true,
        (!u.busy()).then_some(Action::CheckUpdate),
    );
    button(
        c,
        t,
        (x + 28, top + 276, 300),
        "Télécharger et vérifier",
        false,
        (!u.busy() && u.available().is_some()).then_some(Action::DownloadUpdate),
    );
    button(
        c,
        t,
        (x + 28, top + 332, 300),
        "Installer la mise à jour",
        false,
        u.staged.is_some().then_some(Action::InstallUpdate),
    );
    button(
        c,
        t,
        (x + 28, top + 388, 300),
        "Notes de version",
        false,
        u.manifest.is_some().then_some(Action::CopyNotes),
    );
    let note = l(app, "L'installateur officiel met à jour l'application PeaceEmu actuelle, pas ce dossier d'interface.", "The official installer updates the current PeaceEmu app, not this interface folder.");
    c.text(x + 28, top + 470, note, 14.0, Regular, t.dim, w - 60);
}

pub fn render(c: &mut Canvas, app: &mut Backend) {
    let _profile_scope =
        ghostengine::ProfileScope::new("ui::render_page", file!(), line!(), module_path!());
    c.hits.clear();
    c.english = app.english();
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
    dialogs(c, app, t);
    if !app.message.is_empty() {
        c.bx(t.x, H as i32 - 44, t.w, 34, 10, t.inner);
        c.text(
            t.x + 14,
            H as i32 - 22,
            &crate::i18n::message(app.english(), &app.message),
            14.0,
            Medium,
            t.fg,
            t.w - 28,
        );
    }
}
