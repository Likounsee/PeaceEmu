//! Page Bibliothèque et panneau de détail d'un jeu.

#![allow(unused_imports)]

use super::*;

pub(crate) fn library(c: &mut Canvas, app: &mut Backend, t: Theme) {
    let (x, w, y) = (t.x, t.w, t.y);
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
    // Sélecteur de console : une pastille par console, avec son nombre de jeux.
    // Les pastilles passent à la ligne si une future liste de consoles est longue.
    let (mut chip_x, mut chip_y) = (x, y + 66);
    for (i, console) in app.consoles().iter().enumerate() {
        let count = if i == 0 {
            app.games.len()
        } else {
            app.console_count(console)
        };
        let label = format!("{console} · {count}");
        let chip_w = (c.width(&label, 15.0, Medium) as i32 + 40).max(110);
        if chip_x + chip_w > x + grid_width as i32 && chip_x > x {
            chip_x = x;
            chip_y += 52;
        }
        button(
            c,
            t,
            (chip_x, chip_y, chip_w as u32),
            &label,
            app.filter == i,
            Some(Action::Filter(i)),
        );
        chip_x += chip_w + 12;
    }
    let grid_top = chip_y + 62;
    let grid_bottom = y + 700;
    let rows = app.library_rows(LIBRARY_COLUMNS);
    app.scroll = app.scroll.min(rows.len().saturating_sub(1));
    let step = (grid_width as i32 + 20) / LIBRARY_COLUMNS as i32;
    let mut row_y = grid_top;
    let mut shown = 0;
    for row in rows.iter().skip(app.scroll) {
        match row {
            LibraryRow::Header(console, count) => {
                if row_y + 40 + 240 > grid_bottom && shown > 0 {
                    break;
                }
                c.text(x, row_y + 22, console, 20.0, Bold, t.fg, 400);
                c.text(
                    x + 12 + c.width(console, 20.0, Bold) as i32,
                    row_y + 22,
                    &format!("{count}"),
                    15.0,
                    Medium,
                    t.dim,
                    80,
                );
                row_y += 40;
            }
            LibraryRow::Cards(games) => {
                if row_y + 240 > grid_bottom && shown > 0 {
                    break;
                }
                for (slot, &index) in games.iter().enumerate() {
                    card_game(
                        c,
                        app,
                        t,
                        index,
                        x + slot as i32 * step,
                        row_y,
                        step as u32 - 20,
                        186,
                    );
                }
                row_y += 250;
            }
        }
        shown += 1;
    }
    if rows.is_empty() {
        c.text(
            x,
            grid_top + 40,
            "Aucun jeu à afficher.",
            20.0,
            Medium,
            t.dim,
            600,
        );
    }
    if rows.len() > app.scroll + shown || app.scroll > 0 {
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

pub fn detail_panel(c: &mut Canvas, app: &Backend, t: Theme) {
    let (x, w, y) = (t.x, t.w, t.y);
    let dx = x + w as i32 - 306;
    c.bx(dx, y + 66, 306, 650, 18, t.card);
    let Some(game) = app.current() else {
        c.text(
            dx + 20,
            y + 110,
            "Aucun jeu sélectionné",
            17.0,
            Medium,
            t.dim,
            266,
        );
        return;
    };
    if app.show_info {
        button(
            c,
            t,
            (dx + 20, y + 82, 266),
            l(app, "◀ Retour au jeu", "◀ Back to game"),
            false,
            Some(Action::ToggleInfo),
        );
        let entry = app.entry(&game.path);
        let none = l(app, "inconnu", "unknown").to_owned();
        let (format, system, detection, validation) = entry.map_or(
            (
                none.clone(),
                none.clone(),
                none.clone(),
                game.validation.clone(),
            ),
            |e| {
                (
                    e.format_hint().unwrap_or(&none).to_owned(),
                    e.compatible_system_hint().unwrap_or(&none).to_owned(),
                    match e.format_detection() {
                        ContentFormatDetection::Pending => {
                            l(app, "En attente", "Pending").to_owned()
                        }
                        ContentFormatDetection::NoMatch => {
                            l(app, "Aucune correspondance", "No match").to_owned()
                        }
                        ContentFormatDetection::Detected(name) => name.to_string(),
                        ContentFormatDetection::Ambiguous(names) => {
                            format!("{} {}", l(app, "Ambigu :", "Ambiguous:"), names.join(", "))
                        }
                        ContentFormatDetection::NeedsMoreData => {
                            l(app, "Données insuffisantes", "Needs more data").to_owned()
                        }
                    },
                    match e.validation() {
                        ContentValidation::Rejected(reason) => {
                            format!("{} {reason}", l(app, "Refusée :", "Rejected:"))
                        }
                        _ => crate::i18n::translate(app.english(), &game.validation).to_owned(),
                    },
                )
            },
        );
        let mut yy = y + 154;
        for (label, value) in [
            (l(app, "Chemin", "Path"), game.path.display().to_string()),
            (l(app, "Format indiqué", "Format hint"), format),
            (l(app, "Système indiqué", "System hint"), system),
            (l(app, "Détection", "Detection"), detection),
            ("Validation", validation),
        ] {
            c.text(dx + 20, yy, label, 12.0, Bold, t.dim, 266);
            // les chemins n'ont pas d'espaces : découpage par caractères
            let chars: Vec<char> = value.chars().collect();
            let lines: Vec<String> = chars
                .chunks(34)
                .take(5)
                .map(|chunk| chunk.iter().collect())
                .collect();
            for (i, line) in lines.iter().enumerate() {
                c.text(
                    dx + 20,
                    yy + 22 + i as i32 * 19,
                    line,
                    13.0,
                    Regular,
                    t.fg,
                    266,
                );
            }
            yy += 46 + lines.len() as i32 * 19;
        }
        return;
    }
    c.cover(
        (dx + 20, y + 82, 266, 170),
        app.covers.get(&game.path).map(|p| p.as_path()),
        &game.title,
    );
    c.text(dx + 20, y + 284, &game.title, 22.0, Bold, t.fg, 266);
    let extension = game
        .path
        .extension()
        .unwrap_or_default()
        .to_string_lossy()
        .to_uppercase();
    c.text(
        dx + 20,
        y + 314,
        &format!(
            "{extension} · {}",
            if game.available {
                size_label(game.size, app.english())
            } else {
                l(app, "taille indisponible", "size unavailable").to_owned()
            }
        ),
        14.0,
        Regular,
        t.dim,
        266,
    );
    c.text(dx + 20, y + 342, &game.console, 14.0, Medium, t.fg, 266);
    c.text(
        dx + 20,
        y + 370,
        if game.available {
            l(
                app,
                "Fichier trouvé · validation au lancement",
                "File found · validation pending at launch",
            )
        } else {
            l(
                app,
                "Introuvable · à réimporter",
                "Missing · re-import required",
            )
        },
        13.0,
        Regular,
        t.dim,
        266,
    );
    c.text(
        dx + 20,
        y + 394,
        &game.validation,
        13.0,
        Regular,
        t.dim,
        266,
    );
    let running = app.running_index(&game.path);
    if let Some(i) = running {
        running_controls(c, app, t, dx + 20, y + 408, i);
    } else {
        button(
            c,
            t,
            (dx + 20, y + 408, 266),
            l(app, "▶  Lancer le jeu", "▶  Launch game"),
            true,
            game.available.then_some(Action::Play),
        );
        button(
            c,
            t,
            (dx + 20, y + 460, 266),
            l(app, "Modifier le jeu…", "Edit game…"),
            false,
            Some(Action::EditGame),
        );
        button(
            c,
            t,
            (dx + 20, y + 512, 266),
            "Retirer de la bibliothèque",
            false,
            Some(Action::Remove),
        );
    }
    let info_y = if running.is_some() { y + 616 } else { y + 564 };
    button(
        c,
        t,
        (dx + 20, info_y, 266),
        l(app, "Informations du fichier", "File information"),
        false,
        Some(Action::ToggleInfo),
    );
}

/// Commandes de la partie en cours (remplacent « Lancer » tant que le jeu tourne).
fn running_controls(c: &mut Canvas, app: &Backend, t: Theme, x: i32, y: i32, session: usize) {
    let paused = app.sessions[session].paused;
    let commands = [
        (
            l(
                app,
                if paused { "Reprendre" } else { "Pause" },
                if paused { "Resume" } else { "Pause" },
            ),
            if paused { "RESUME" } else { "PAUSE" },
        ),
        (l(app, "Fermer le jeu", "Close game"), "QUIT"),
        (l(app, "Sauver l'état", "Save state"), "SAVE_STATE"),
        (l(app, "Charger l'état", "Load state"), "LOAD_STATE"),
        (l(app, "Réinitialiser", "Reset"), "RESET"),
        (l(app, "Plein écran", "Fullscreen"), "FULLSCREEN"),
    ];
    for (n, (label, command)) in commands.into_iter().enumerate() {
        button(
            c,
            t,
            (x + (n as i32 % 2) * 138, y + (n as i32 / 2) * 52, 128),
            label,
            n == 0,
            Some(Action::Session(session, command)),
        );
    }
    button(
        c,
        t,
        (x, y + 156, 266),
        "Turbo",
        false,
        Some(Action::Session(session, "TOGGLE_TURBO")),
    );
}
