//! Page Accueil.

#![allow(unused_imports)]

use super::*;

pub fn home(c: &mut Canvas, app: &Backend, t: Theme) {
    let (x, w, y) = (t.x, t.w, t.y);
    header(
        c,
        t,
        "Accueil",
        l(
            app,
            "Vue d’ensemble de votre collection et de vos parties.",
            "Overview of your collection and your games.",
        ),
    );
    button(
        c,
        t,
        (x + w as i32 - 220, y + 14, 220),
        "Importer des jeux…",
        true,
        Some(Action::Import),
    );
    let consoles = usize::from(
        app.installed.is_some() || !crate::nes_module_manager::available_module_ids().is_empty(),
    );
    let metrics = [
        (
            l(app, "BIBLIOTHÈQUE", "LIBRARY").to_owned(),
            app.games.len().to_string(),
            l(app, "jeux importés", "imported items").to_owned(),
        ),
        (
            l(app, "EN COURS", "RUNNING").to_owned(),
            app.running().to_string(),
            l(app, "jeu ouvert", "game open").to_owned(),
        ),
        (
            l(app, "SYSTÈMES", "SYSTEMS").to_owned(),
            consoles.to_string(),
            l(app, "cœurs enregistrés", "registered cores").to_owned(),
        ),
    ];
    let step = (w as i32 + 16) / 3;
    for (i, (label, value, detail)) in metrics.iter().enumerate() {
        let cx = x + i as i32 * step;
        c.bx(cx, y + 88, step as u32 - 16, 112, 16, t.card);
        c.text(cx + 20, y + 112, label, 12.0, Bold, t.dim, step as u32 - 56);
        c.text(cx + 20, y + 158, value, 38.0, Bold, t.fg, step as u32 - 56);
        c.text(
            cx + 20,
            y + 184,
            detail,
            13.0,
            Regular,
            t.dim,
            step as u32 - 56,
        );
    }
    c.text(
        x,
        y + 236,
        l(app, "Reprendre", "Pick up where you left off"),
        19.0,
        Bold,
        t.fg,
        600,
    );
    button(
        c,
        t,
        (x + w as i32 - 220, y + 210, 220),
        "Ouvrir la bibliothèque",
        false,
        Some(Action::Go(Page::Library)),
    );
    c.bx(x, y + 262, w, 350, 16, t.card);
    if app.games.is_empty() {
        c.text(
            x + 28,
            y + 320,
            "Ta bibliothèque commence ici",
            24.0,
            Bold,
            t.fg,
            w - 60,
        );
        c.text(
            x + 28,
            y + 354,
            l(
                app,
                "Importe une ROM pour l'ajouter à ta collection.",
                "Import a ROM to add it to your collection.",
            ),
            15.0,
            Regular,
            t.dim,
            w - 60,
        );
        button(
            c,
            t,
            (x + 28, y + 378, 260),
            "Importer des jeux…",
            true,
            Some(Action::Import),
        );
    }
    for (row, (index, game)) in app.games.iter().enumerate().take(5).enumerate() {
        let yy = y + 274 + row as i32 * 66;
        c.cover(
            (x + 20, yy, 80, 54),
            app.covers.get(&game.path).map(|p| p.as_path()),
            &game.title,
        );
        c.text(x + 120, yy + 24, &game.title, 17.0, Bold, t.fg, w - 400);
        let file = game.path.file_name().unwrap_or_default().to_string_lossy();
        c.text(
            x + 120,
            yy + 46,
            &format!("{file}  ·  {}", size_label(game.size, app.english())),
            13.0,
            Regular,
            t.dim,
            w - 400,
        );
        button(
            c,
            t,
            (x + w as i32 - 140, yy + 6, 120),
            l(app, "Ouvrir", "Open"),
            false,
            Some(Action::Open(index)),
        );
    }
    c.bx(x, y + 628, w, 92, 16, t.card);
    c.text(
        x + 24,
        y + 654,
        l(app, "ÉTAT DU PROJET", "PROJECT STATUS"),
        12.0,
        Bold,
        t.dim,
        400,
    );
    c.text(
        x + 24,
        y + 680,
        l(app, "Développement en cours", "Actively in development"),
        17.0,
        Bold,
        t.fg,
        500,
    );
    c.text(
        x + 24,
        y + 704,
        l(
            app,
            "La bibliothèque et la gestion des sessions sont disponibles. La compatibilité dépend des cœurs intégrés.",
            "Library and session management are available. Compatibility depends on the cores included in this build.",
        ),
        14.0,
        Regular,
        t.dim,
        w - 60,
    );
}
