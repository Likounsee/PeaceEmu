//! Page Paramètres : onglets Apparence, Commandes, Application, Mises à jour.

#![allow(unused_imports)]

use super::*;

mod appearance;
mod application;
mod controls;
mod update_tab;

pub(crate) use appearance::*;
pub(crate) use application::*;
pub(crate) use controls::*;
pub(crate) use update_tab::*;

pub(crate) fn settings(c: &mut Canvas, app: &mut Backend, t: Theme) {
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
    c.bx(x, top, w, 540, 18, t.card);
    match app.tab {
        0 => appearance_tab(c, app, t, x, top),
        1 => {
            button(
                c,
                t,
                (x + 28, top + 22, 130),
                "NES",
                app.controls_profile == 0,
                Some(Action::ControlProfile(0)),
            );
            button(
                c,
                t,
                (x + 170, top + 22, 210),
                "Game Boy / Color / Advance",
                app.controls_profile == 1,
                Some(Action::ControlProfile(1)),
            );
            let is_gba = app.controls_profile == 1;
            c.text(
                x + 28,
                top + 66,
                if is_gba {
                    "Manette GB / GBC / GBA"
                } else {
                    "Manette NES — Joueur 1"
                },
                20.0,
                Bold,
                t.fg,
                500,
            );
            c.text(x + 28, top + 94, "Clique une touche puis appuie sur la nouvelle. Échap annule. Si elle est déjà prise, les deux actions échangent.", 15.0, Regular, t.dim, w - 60);
            controller(c, app, t, x + 28, top + 118);
            if is_gba {
                const LABELS: [&str; 10] = [
                    "A", "B", "Select", "Start", "Droite", "Gauche", "Haut", "Bas", "R", "L",
                ];
                for (i, action) in GBA_ACTIONS.into_iter().enumerate() {
                    let (cx, cy) = (
                        x + 616 + (i as i32 / 5) * 312,
                        top + 122 + (i as i32 % 5) * 44,
                    );
                    c.text(cx, cy + 25, LABELS[i], 15.0, Medium, t.fg, 78);
                    let capturing = app.capture == Some(action);
                    let key = if capturing {
                        "Appuie…".to_owned()
                    } else {
                        app.key_label(action)
                    };
                    button(
                        c,
                        t,
                        (cx + 72, cy, 218),
                        &key,
                        capturing,
                        Some(Action::Capture(action)),
                    );
                }
            } else {
                const LABELS: [&str; 8] = [
                    "Haut", "Bas", "Gauche", "Droite", "A", "B", "Start", "Select",
                ];
                for (i, action) in NES_ACTIONS.into_iter().enumerate() {
                    let (cx, cy) = (
                        x + 616 + (i as i32 / 4) * 312,
                        top + 132 + (i as i32 % 4) * 56,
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
            }
            button(
                c,
                t,
                (x + 28, top + 370, 190),
                "Réinitialiser",
                false,
                Some(Action::ResetKeys),
            );
            if app.capture.is_some() {
                button(
                    c,
                    t,
                    (x + 230, top + 370, 160),
                    "Annuler",
                    false,
                    Some(Action::CancelCapture),
                );
            }
            turbo_bar(c, app, t, x + 28, top + 420);
            let installed = if is_gba {
                app.installed_gba.is_some()
            } else {
                app.installed.is_some()
            };
            if !installed {
                c.text(
                    x + 28,
                    top + 490,
                    if is_gba {
                        l(
                            app,
                            "Module GBA non installé : installe-le depuis la page Systèmes.",
                            "GBA module not installed: install it from the Systems page.",
                        )
                    } else {
                        l(
                            app,
                            "Module NES non installé : installe-le depuis la page Systèmes.",
                            "NES module not installed: install it from the Systems page.",
                        )
                    },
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
