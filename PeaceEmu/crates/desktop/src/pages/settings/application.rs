//! Onglet Application : à propos et diagnostic.

#![allow(unused_imports)]

use super::super::*;

pub fn application_tab(c: &mut Canvas, app: &Backend, t: Theme, x: i32, top: i32, w: u32) {
    let column = w / 2 - 50;
    let lx = x + 28;
    c.text(
        lx,
        top + 42,
        l(app, "À propos", "About"),
        20.0,
        Bold,
        t.fg,
        column,
    );
    c.text(
        lx,
        top + 74,
        &format!("PeaceEmu v{}", env!("CARGO_PKG_VERSION")),
        16.0,
        Medium,
        t.fg,
        column,
    );
    let mut yy = top + 102;
    for text in [
        l(
            app,
            "PeaceEmu est en cours de développement. Chaque console fonctionne grâce à son module : installe-le depuis la page Systèmes.",
            "PeaceEmu is under development. Each console runs through its own module: install it from the Systems page.",
        ),
        l(
            app,
            "Lancer un jeu ne garantit pas sa compatibilité.",
            "Launching a game does not guarantee its compatibility.",
        ),
        l(
            app,
            "Les chemins de la bibliothèque et les préférences sont enregistrés automatiquement dans ta configuration utilisateur.",
            "Library paths and preferences are saved automatically in your user configuration.",
        ),
    ] {
        yy += wrapped(c, lx, yy, text, 14.0, t.dim, column, 4) * 21 + 10;
    }
    let rx = x + w as i32 / 2 + 10;
    c.text(rx, top + 42, "Diagnostic", 20.0, Bold, t.fg, column);
    for (i, (label, value)) in app.diagnostics().iter().enumerate() {
        let yy = top + 76 + i as i32 * 38;
        c.text(rx, yy, label, 13.0, Regular, t.dim, 220);
        c.text(rx + 230, yy, value, 13.0, Medium, t.fg, column - 230);
    }
    button(
        c,
        t,
        (rx, top + 460, 240),
        l(app, "Copier le diagnostic", "Copy diagnostics"),
        true,
        Some(Action::CopyDiagnostics),
    );
}
