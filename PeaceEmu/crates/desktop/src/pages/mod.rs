//! Pages de PeaceEmu (disposition Console de salon, modes clair et sombre).
//!
//! - `mod.rs` : navigation, thème, coque commune et `render`
//! - `widgets.rs` : boutons, en-têtes, lignes, cartes de jeu
//! - une page par fichier ; `settings/` regroupe un fichier par onglet

#![allow(unused_imports)]

use crate::backend::{
    Action, Backend, LibraryRow, Page, Typing, ACCENTS, GBA_ACTIONS, LIBRARY_COLUMNS, NES_ACTIONS,
};
use crate::draw::{rgb, rgba, Canvas, Weight, H, W};
use ghostengine::Color;
use host_app::library::{ContentFormatDetection, ContentValidation};
use Weight::{Bold, Medium, Regular};

mod dialogs;
mod home;
mod library;
mod settings;
mod systems;
mod widgets;

pub(crate) use dialogs::*;
pub(crate) use home::*;
pub(crate) use library::*;
pub(crate) use settings::*;
pub(crate) use systems::*;
pub(crate) use widgets::*;

pub fn l<'a>(app: &Backend, fr: &'a str, en: &'a str) -> &'a str {
    if app.english() {
        en
    } else {
        fr
    }
}

pub const NAV: [(Page, &str); 4] = [
    (Page::Home, "Accueil"),
    (Page::Library, "Bibliothèque"),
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

pub(crate) fn theme(app: &Backend) -> Theme {
    let [r, g, b] = app.accent;
    let acc = Color::rgb(r, g, b);
    let light = u32::from(r) * 3 + u32::from(g) * 6 + u32::from(b) > 1300;
    let onacc = if light { rgb(0x06150f) } else { rgb(0xffffff) };
    if app.dark {
        Theme {
            card: rgba(0xffffff, 20),
            inner: rgba(0xffffff, 26),
            fg: rgb(0xffffff),
            dim: rgb(0x9fb4bb),
            acc,
            onacc,
            x: 64,
            w: 1472,
            y: 118,
        }
    } else {
        Theme {
            card: rgb(0xffffff),
            inner: rgb(0xe4ece8),
            fg: rgb(0x10241f),
            dim: rgb(0x566b64),
            acc,
            onacc,
            x: 64,
            w: 1472,
            y: 118,
        }
    }
}

/// Barre du haut : logo à gauche, navigation alignée à droite sur le bord
/// du contenu (même bord droit que le bouton « Importer des jeux »).
pub(crate) fn shell(c: &mut Canvas, app: &Backend, t: Theme) {
    c.accent_background_cached(app.dark, app.accent);
    c.logo(24, 28, 48);
    c.text(84, 60, "PeaceEmu", 24.0, Bold, t.fg, 160);
    const BUTTON_W: i32 = 190;
    const STEP: i32 = 202;
    let right = t.x + t.w as i32;
    let first = right - ((NAV.len() as i32 - 1) * STEP + BUTTON_W);
    for (i, (page, label)) in NAV.iter().enumerate() {
        button(
            c,
            t,
            (first + i as i32 * STEP, 34, BUTTON_W as u32),
            label,
            app.page == *page,
            Some(Action::Go(*page)),
        );
    }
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
        Page::Systems => systems(c, app, t),
        Page::Settings => settings(c, app, t),
    }
    dialogs(c, app, t);
}
