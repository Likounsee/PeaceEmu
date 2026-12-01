//! Contenu des pages repris fonction par fonction de l'application actuelle.

use crate::backend::{Action, Backend, Page, Typing, ACCENTS};
use crate::draw::{rgb, rgba, Canvas, Weight, H, W};
use crate::pages::{button, header, l, Theme};
use ghostengine::Color;
use host_app::library::{ContentFormatDetection, ContentValidation};
use Weight::{Bold, Medium, Regular};

pub fn size_label(bytes: u64, english: bool) -> String {
    let (kib, mib) = if english {
        ("KiB", "MiB")
    } else {
        ("Kio", "Mio")
    };
    if bytes >= 1024 * 1024 {
        format!("{:.2} {mib}", bytes as f64 / 1_048_576.0)
    } else if bytes >= 1024 {
        format!("{:.1} {kib}", bytes as f64 / 1024.0)
    } else {
        format!("{bytes} {}", if english { "B" } else { "o" })
    }
}

/// Texte réparti sur plusieurs lignes ; renvoie le nombre de lignes.
#[allow(clippy::too_many_arguments)]
fn wrapped(
    c: &mut Canvas,
    x: i32,
    y: i32,
    text: &str,
    size: f32,
    color: Color,
    width: u32,
    max_lines: usize,
) -> i32 {
    let mut lines = Vec::new();
    for paragraph in text.split('\n') {
        let mut line = String::new();
        for word in paragraph.split_whitespace() {
            let candidate = if line.is_empty() {
                word.to_owned()
            } else {
                format!("{line} {word}")
            };
            if !line.is_empty() && c.width(&candidate, size, Regular) > width as f32 {
                lines.push(std::mem::replace(&mut line, word.to_owned()));
            } else {
                line = candidate;
            }
        }
        lines.push(line);
    }
    for (i, line) in lines.iter().take(max_lines).enumerate() {
        c.text(
            x,
            y + i as i32 * (size as i32 + 7),
            line,
            size,
            Regular,
            color,
            width,
        );
    }
    lines.len().min(max_lines) as i32
}

pub fn home(c: &mut Canvas, app: &Backend, t: Theme) {
    let (x, w, y) = (t.x, t.w, t.y);
    header(
        c,
        t,
        "Accueil",
        l(
            app,
            "Vue d’ensemble de votre collection et de vos sessions.",
            "Overview of your collection and sessions.",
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
            app.text("ui.home_page.009"),
            app.games.len().to_string(),
            app.text("ui.home_page.010"),
        ),
        (
            "SESSIONS".to_owned(),
            app.running().to_string(),
            app.text("ui.home_page.011"),
        ),
        (
            app.text("ui.home_page.012"),
            consoles.to_string(),
            app.text("ui.home_page.013"),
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
        &app.text("ui.home_page.014"),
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
        &app.text("ui.home_page.020"),
        12.0,
        Bold,
        t.dim,
        400,
    );
    c.text(
        x + 24,
        y + 680,
        &app.text("ui.home_page.021"),
        17.0,
        Bold,
        t.fg,
        500,
    );
    c.text(
        x + 24,
        y + 704,
        &app.text("ui.home_page.022"),
        14.0,
        Regular,
        t.dim,
        w - 60,
    );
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
    let name = if app.typing == Typing::Rename {
        format!("{}|", app.edit)
    } else {
        game.title.clone()
    };
    c.text(dx + 20, y + 284, &name, 22.0, Bold, t.fg, 266);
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
    button(
        c,
        t,
        (dx + 20, y + 408, 266),
        "▶  Lancer",
        true,
        game.available.then_some(Action::Play),
    );
    button(
        c,
        t,
        (dx + 20, y + 460, 128),
        if app.typing == Typing::Rename {
            "Entrée = OK"
        } else {
            "Renommer"
        },
        false,
        Some(Action::Rename),
    );
    button(
        c,
        t,
        (dx + 158, y + 460, 128),
        "Jaquette…",
        false,
        Some(Action::Cover),
    );
    button(
        c,
        t,
        (dx + 20, y + 512, 128),
        "Nom d'origine",
        false,
        app.has_custom_name(&game.path).then_some(Action::ResetName),
    );
    button(
        c,
        t,
        (dx + 158, y + 512, 128),
        "Retirer jaquette",
        false,
        app.covers
            .contains_key(&game.path)
            .then_some(Action::RemoveCover),
    );
    button(
        c,
        t,
        (dx + 20, y + 564, 266),
        "Retirer de la bibliothèque",
        false,
        Some(Action::Remove),
    );
    button(
        c,
        t,
        (dx + 20, y + 616, 266),
        l(app, "Informations du fichier", "File information"),
        false,
        Some(Action::ToggleInfo),
    );
}

/// Réglage turbo : curseur de 0,5× à 4,0× par pas de 0,1 et coupure du son.
fn turbo_bar(c: &mut Canvas, app: &Backend, t: Theme, x: i32, y: i32) {
    c.text(
        x,
        y + 27,
        l(app, "Vitesse turbo", "Turbo speed"),
        15.0,
        Medium,
        t.fg,
        130,
    );
    let left = x + 140;
    c.bx(left, y + 18, 360, 6, 3, t.inner);
    let knob = left + ((app.turbo_speed * 10.0).round() as i32 - 5) * 10;
    c.bx(left, y + 18, (knob - left + 5).max(6) as u32, 6, 3, t.acc);
    c.bx(knob - 3, y + 9, 16, 24, 8, t.acc);
    for tenths in 5u8..=40 {
        c.hit(
            left + i32::from(tenths - 5) * 10,
            y,
            10,
            42,
            Action::TurboSet(tenths),
        );
    }
    c.text(
        left + 380,
        y + 27,
        &format!("{:.1}×", app.turbo_speed),
        17.0,
        Bold,
        t.fg,
        60,
    );
    let label = if app.turbo_mute {
        l(
            app,
            "Couper le son en turbo : oui",
            "Mute audio during turbo: yes",
        )
    } else {
        l(
            app,
            "Couper le son en turbo : non",
            "Mute audio during turbo: no",
        )
    };
    button(
        c,
        t,
        (left + 460, y, 290),
        label,
        false,
        Some(Action::TurboMute),
    );
}

/// Sessions réellement lancées dans le module NES.
pub fn session_list(c: &mut Canvas, app: &Backend, t: Theme) {
    let (x, w, y) = (t.x, t.w, t.y);
    if app.sessions.is_empty() {
        c.bx(x, y + 96, w, 220, 18, t.card);
        c.text(
            x + 36,
            y + 170,
            "Aucune session ouverte",
            28.0,
            Bold,
            t.fg,
            w - 70,
        );
        c.text(
            x + 36,
            y + 206,
            "Lance un jeu depuis la bibliothèque.",
            16.0,
            Regular,
            t.dim,
            w - 70,
        );
        button(
            c,
            t,
            (x + 36, y + 232, 240),
            "Ouvrir la bibliothèque",
            true,
            Some(Action::Go(Page::Library)),
        );
        return;
    }
    turbo_bar(c, app, t, x, y + 88);
    let first = app.scroll.min(app.sessions.len().saturating_sub(3));
    for (row, (i, session)) in app
        .sessions
        .iter()
        .enumerate()
        .skip(first)
        .take(3)
        .enumerate()
    {
        let yy = y + 144 + row as i32 * 178;
        c.bx(x, yy, w, 164, 18, t.card);
        let title = app.title_of(&session.path);
        c.cover(
            (x + 20, yy + 18, 64, 64),
            app.covers.get(&session.path).map(|p| p.as_path()),
            &title,
        );
        c.text(x + 104, yy + 38, &title, 22.0, Bold, t.fg, w - 320);
        let state = match (session.running, session.paused) {
            (false, _) => l(
                app,
                "Arrêtée · sauvegardes conservées",
                "Stopped · saves retained",
            )
            .to_owned(),
            (true, true) => format!(
                "{} · PID {}",
                l(app, "En pause · module NES", "Paused · NES module"),
                session.pid
            ),
            (true, false) => format!(
                "{} · PID {}",
                l(app, "En cours · module NES", "Running · NES module"),
                session.pid
            ),
        };
        c.text(x + 104, yy + 62, &state, 14.0, Medium, t.fg, w - 320);
        c.text(
            x + 104,
            yy + 84,
            &session.path.display().to_string(),
            12.0,
            Regular,
            t.dim,
            w - 320,
        );
        button(
            c,
            t,
            (x + w as i32 - 180, yy + 18, 156),
            "Diagnostic",
            false,
            Some(Action::SessionDiagnostics(i)),
        );
        if session.running {
            let commands = [
                (
                    if session.paused { "Reprendre" } else { "Pause" },
                    if session.paused { "RESUME" } else { "PAUSE" },
                ),
                ("Sauver l'état", "SAVE_STATE"),
                ("Charger l'état", "LOAD_STATE"),
                ("Réinitialiser", "RESET"),
                ("Plein écran", "FULLSCREEN"),
                ("Turbo", "TOGGLE_TURBO"),
                (l(app, "Fermer le jeu", "Close game"), "QUIT"),
            ];
            let step = (w as i32 - 40) / 7;
            for (n, (label, command)) in commands.into_iter().enumerate() {
                button(
                    c,
                    t,
                    (x + 24 + n as i32 * step, yy + 106, step as u32 - 10),
                    label,
                    n == 0,
                    Some(Action::Session(i, command)),
                );
            }
        } else {
            button(
                c,
                t,
                (x + 24, yy + 106, 200),
                l(app, "Relancer la session", "Relaunch session"),
                true,
                Some(Action::Relaunch(i)),
            );
            button(
                c,
                t,
                (x + 236, yy + 106, 220),
                "Retirer de la liste",
                false,
                Some(Action::Forget(i)),
            );
        }
    }
    if app.sessions.len() > 3 {
        button(
            c,
            t,
            (x, y + 680, 130),
            "▲ Précédent",
            false,
            Some(Action::Scroll(-1)),
        );
        button(
            c,
            t,
            (x + 142, y + 680, 130),
            "▼ Suivant",
            false,
            Some(Action::Scroll(1)),
        );
    }
}

fn stage_label<'a>(app: &Backend, stage: &str) -> &'a str {
    let (fr, en) = match stage {
        "prepare" => ("Préparation", "Preparing"),
        "catalogue" => (
            "Récupération des informations",
            "Fetching release information",
        ),
        "download" => ("Téléchargement du module", "Downloading module"),
        "download_checksum" => (
            "Téléchargement du fichier de contrôle",
            "Downloading checksum",
        ),
        "verify" => ("Vérification de l’intégrité", "Integrity verification"),
        "extract_skipped" => ("Décompression : non nécessaire", "Extraction: not required"),
        "install" => ("Installation des fichiers", "Installing files"),
        "finalize" => ("Finalisation", "Finalizing"),
        "done" => ("Installation terminée", "Installation complete"),
        _ => ("En cours", "In progress"),
    };
    l(app, fr, en)
}

pub fn systems(c: &mut Canvas, app: &Backend, t: Theme) {
    let (x, w, y) = (t.x, t.w, t.y);
    header(c, t, "Systèmes et modules", l(app, "Installez une console : elle sera ajoutée directement à PeaceEmu et prête à être utilisée.", "Install a console to add it directly to PeaceEmu, ready to use."));
    for (i, brand) in ["Nintendo", "Xbox", "PlayStation"].iter().enumerate() {
        button(
            c,
            t,
            (x + i as i32 * 176, y + 90, 164),
            brand,
            app.brand == i,
            Some(Action::Brand(i)),
        );
    }
    c.bx(x, y + 150, w, 190, 18, t.card);
    if app.brand != 0 {
        c.text(
            x + 28,
            y + 220,
            l(
                app,
                "Aucune console disponible pour le moment.",
                "No console available yet.",
            ),
            17.0,
            Medium,
            t.dim,
            w - 60,
        );
        return;
    }
    let available = !crate::nes_module_manager::available_module_ids().is_empty();
    c.bx(x + 24, y + 174, 56, 56, 12, t.inner);
    c.text(x + 38, y + 209, "NI", 18.0, Bold, t.fg, 40);
    c.text(x + 100, y + 196, "Nintendo (NES)", 22.0, Bold, t.fg, 400);
    c.text(
        x + 100,
        y + 220,
        "Nintendo Entertainment System",
        13.0,
        Regular,
        t.dim,
        400,
    );
    let status = match &app.installed {
        Some(path) => {
            let version = path
                .parent()
                .and_then(|p| p.file_name())
                .and_then(|n| n.to_str())
                .and_then(|n| n.strip_prefix("nes-module-"))
                .unwrap_or("?");
            format!("{} · v{version}", l(app, "Installé", "Installed"))
        }
        None if available => l(app, "Disponible", "Available").to_owned(),
        None => l(
            app,
            "Indisponible sur cette plateforme (module Windows 64 bits)",
            "Unavailable on this platform (64-bit Windows module)",
        )
        .to_owned(),
    };
    c.text(x + 100, y + 248, &status, 14.0, Medium, t.fg, w - 600);
    let idle = app.job_label().is_none();
    let label = app.job_label().unwrap_or(if app.installed.is_some() {
        l(app, "Mettre à jour", "Update")
    } else {
        "Installer"
    });
    button(
        c,
        t,
        (x + w as i32 - 250, y + 176, 226),
        label,
        true,
        (idle && available).then_some(Action::Install),
    );
    if app.installed.is_some() {
        button(
            c,
            t,
            (x + w as i32 - 250, y + 230, 226),
            "Désinstaller",
            false,
            idle.then_some(Action::Uninstall),
        );
    }
    c.text(x + 28, y + 310, "Seuls les fichiers du module sont supprimés ; jeux, sauvegardes et paramètres sont conservés.", 14.0, Regular, t.dim, w - 60);
    if let Some((percent, stage, detail)) = &app.progress {
        c.bx(x, y + 360, w, 130, 18, t.card);
        c.text(
            x + 28,
            y + 394,
            l(
                app,
                "Installation de Nintendo (NES)",
                "Nintendo (NES) installation",
            ),
            17.0,
            Bold,
            t.fg,
            500,
        );
        c.text(
            x + w as i32 - 90,
            y + 394,
            &format!("{percent} %"),
            17.0,
            Bold,
            t.fg,
            70,
        );
        c.bx(x + 28, y + 412, w - 56, 12, 6, t.inner);
        c.bx(
            x + 28,
            y + 412,
            ((w - 56) * u32::from((*percent).min(100)) / 100).max(12),
            12,
            6,
            t.acc,
        );
        c.text(
            x + 28,
            y + 450,
            stage_label(app, stage),
            14.0,
            Medium,
            t.fg,
            w - 60,
        );
        c.text(x + 28, y + 472, detail, 12.0, Regular, t.dim, w - 60);
    }
}

fn rgb_to_hsv(rgb: [u8; 3]) -> (f32, f32, f32) {
    let r = f32::from(rgb[0]) / 255.0;
    let g = f32::from(rgb[1]) / 255.0;
    let b = f32::from(rgb[2]) / 255.0;
    let max = r.max(g).max(b);
    let min = r.min(g).min(b);
    let delta = max - min;
    let hue = if delta <= f32::EPSILON {
        0.0
    } else if max == r {
        60.0 * ((g - b) / delta).rem_euclid(6.0)
    } else if max == g {
        60.0 * ((b - r) / delta + 2.0)
    } else {
        60.0 * ((r - g) / delta + 4.0)
    };
    (
        hue.rem_euclid(360.0),
        if max <= f32::EPSILON {
            0.0
        } else {
            delta / max
        },
        max,
    )
}

fn hsv_to_rgb(hue: f32, saturation: f32, value: f32) -> [u8; 3] {
    let h = hue.rem_euclid(360.0) / 60.0;
    let s = saturation.clamp(0.0, 1.0);
    let v = value.clamp(0.0, 1.0);
    let chroma = v * s;
    let secondary = chroma * (1.0 - (h.rem_euclid(2.0) - 1.0).abs());
    let (r, g, b) = match h as u32 {
        0 => (chroma, secondary, 0.0),
        1 => (secondary, chroma, 0.0),
        2 => (0.0, chroma, secondary),
        3 => (0.0, secondary, chroma),
        4 => (secondary, 0.0, chroma),
        _ => (chroma, 0.0, secondary),
    };
    let m = v - chroma;
    let byte = |n: f32| ((n + m) * 255.0).round().clamp(0.0, 255.0) as u8;
    [byte(r), byte(g), byte(b)]
}

pub fn appearance_tab(c: &mut Canvas, app: &Backend, t: Theme, x: i32, top: i32) {
    let (hue, saturation, brightness) = rgb_to_hsv(app.accent);
    let px = x + 28;
    let py = top + 62;
    let plane_w = 300_u32;
    let plane_h = 128_u32;
    let hue_color = hsv_to_rgb(hue, 1.0, 1.0);
    c.text(
        x + 28,
        top + 38,
        "Couleur d'accentuation",
        17.0,
        Medium,
        t.fg,
        320,
    );

    // Surface HSV : la couleur de base forme un cadre arrondi visible,
    // tandis que les deux dégradés restent légèrement à l'intérieur du cadre.
    // Cela évite que le remplissage rectangulaire des dégradés déborde sur
    // les quatre coins arrondis du sélecteur.
    c.bx(px - 1, py - 1, plane_w + 2, plane_h + 2, 9, t.inner);
    c.bx(px, py, plane_w, plane_h, 8, Color::rgb(hue_color[0], hue_color[1], hue_color[2]));
    const GRADIENT_INSET: i32 = 3;
    let gradient_area = (
        px + GRADIENT_INSET,
        py + GRADIENT_INSET,
        plane_w - (GRADIENT_INSET as u32 * 2),
        plane_h - (GRADIENT_INSET as u32 * 2),
    );
    c.gradient_stops(
        gradient_area,
        &[(0.0, Color::WHITE), (1.0, Color::rgba(255, 255, 255, 0))],
        true,
    );
    c.gradient_stops(
        gradient_area,
        &[(0.0, Color::rgba(0, 0, 0, 0)), (1.0, Color::BLACK)],
        false,
    );
    let mx = px + (saturation * (plane_w - 1) as f32).round() as i32;
    let my = py + ((1.0 - brightness) * (plane_h - 1) as f32).round() as i32;
    // Curseur contrasté pour rester visible sur toutes les teintes.
    c.bx(mx - 8, my - 8, 16, 16, 8, Color::BLACK);
    c.bx(mx - 5, my - 5, 10, 10, 5, Color::WHITE);
    c.hit(px, py, plane_w, plane_h, Action::AccentSvPicker);

    // Curseur horizontal de teinte.
    let hy = py + plane_h as i32 + 12;
    let hue_stops = [
        (0.0, Color::rgb(255, 0, 0)),
        (0.1667, Color::rgb(255, 255, 0)),
        (0.3333, Color::rgb(0, 255, 0)),
        (0.5, Color::rgb(0, 255, 255)),
        (0.6667, Color::rgb(0, 0, 255)),
        (0.8333, Color::rgb(255, 0, 255)),
        (1.0, Color::rgb(255, 0, 0)),
    ];
    c.bx(px - 1, hy - 1, plane_w + 2, 16, 8, t.inner);
    c.gradient_stops((px, hy, plane_w, 14), &hue_stops, true);
    let hue_x = px + (hue / 360.0 * (plane_w - 1) as f32).round() as i32;
    c.bx(hue_x - 4, hy - 3, 8, 20, 4, Color::BLACK);
    c.bx(hue_x - 2, hy - 2, 4, 18, 2, Color::WHITE);
    c.hit(px, hy - 3, plane_w, 20, Action::AccentHuePicker);

    // Réglages H/S/V et RGB précis, par incréments.
    let vx = x + 365;
    let vy = top + 58;
    let values = [
        ("H", format!("{hue:.0}°"), 0_u8, 5_i16),
        ("S", format!("{:.0}%", saturation * 100.0), 1, 5),
        ("V", format!("{:.0}%", brightness * 100.0), 2, 5),
        ("R", app.accent[0].to_string(), 3, 8),
        ("G", app.accent[1].to_string(), 4, 8),
        ("B", app.accent[2].to_string(), 5, 8),
    ];
    for (index, (label, shown, component, step)) in values.iter().enumerate() {
        let yy = vy + index as i32 * 28;
        c.text(vx, yy + 17, label, 13.0, Medium, t.dim, 22);
        c.text(vx + 24, yy + 17, shown, 13.0, Medium, t.fg, 58);

        let minus_x = vx + 92;
        c.bx(minus_x, yy, 24, 24, 7, t.inner);
        c.text(minus_x + 7, yy + 17, "−", 14.0, Bold, t.fg, 18);
        c.hit(
            minus_x,
            yy,
            24,
            24,
            Action::AdjustAccentComponent(*component, -*step),
        );

        c.bx(minus_x + 30, yy, 24, 24, 7, t.inner);
        c.text(minus_x + 37, yy + 17, "+", 14.0, Bold, t.fg, 18);
        c.hit(
            minus_x + 30,
            yy,
            24,
            24,
            Action::AdjustAccentComponent(*component, *step),
        );
    }

    let hex = if app.typing == Typing::Hex {
        format!("HEX  {}|", app.edit)
    } else {
        format!(
            "HEX  #{:02X}{:02X}{:02X}",
            app.accent[0], app.accent[1], app.accent[2]
        )
    };
    button(
        c,
        t,
        (vx, top + 238, 210),
        &hex,
        app.typing == Typing::Hex,
        Some(Action::HexAccent),
    );

    c.text(x + 28, top + 238, "Préréglages", 13.0, Medium, t.dim, 130);
    for (i, [r, g, b]) in ACCENTS.into_iter().enumerate() {
        let cx = x + 28 + i as i32 * 44;
        if app.accent == [r, g, b] {
            c.bx(cx - 3, top + 260, 34, 34, 17, t.fg);
        }
        c.bx(cx, top + 263, 28, 28, 14, Color::rgb(r, g, b));
        c.hit(cx - 2, top + 261, 32, 32, Action::Accent(i));
    }

    c.text(
        x + 28,
        top + 316,
        "Luminosité du thème",
        17.0,
        Medium,
        t.fg,
        500,
    );
    button(
        c,
        t,
        (x + 28, top + 338, 130),
        "Clair",
        !app.dark,
        Some(Action::Dark(false)),
    );
    button(
        c,
        t,
        (x + 170, top + 338, 130),
        "Sombre",
        app.dark,
        Some(Action::Dark(true)),
    );

    c.text(x + 760, top + 38, "Langue de l’application", 17.0, Medium, t.fg, 300);
    let language_names = [
        ("fr", "Français"),
        ("en", "English"),
        ("es", "Español"),
        ("de", "Deutsch"),
        ("it", "Italiano"),
        ("pt", "Português"),
        ("nl", "Nederlands"),
        ("pl", "Polski"),
        ("ru", "Русский"),
        ("ja", "日本語"),
        ("ko", "한국어"),
        ("zh-CN", "简体中文"),
    ];
    let current_language = language_names
        .iter()
        .find(|(code, _)| *code == app.language)
        .map_or("Français", |(_, name)| *name);
    c.bx(x + 760, top + 60, 300, 40, 8, t.inner);
    c.text(x + 774, top + 86, current_language, 15.0, Medium, t.fg, 250);
    c.text(
        x + 1034,
        top + 86,
        if app.language_menu_open { "▴" } else { "▾" },
        16.0,
        Medium,
        t.dim,
        20,
    );
    c.hit(x + 760, top + 60, 300, 40, Action::ToggleLanguageMenu);
    if app.language_menu_open {
        let menu_y = top + 104;
        let row_height = 30;
        c.bx(x + 760, menu_y, 300, 6 * row_height as u32, 8, t.card);
        for (index, (code, name)) in language_names.iter().enumerate() {
            let column = index / 6;
            let row = index % 6;
            let item_x = x + 764 + column as i32 * 146;
            let row_y = menu_y + row as i32 * row_height;
            let selected = app.language == *code;
            if selected {
                c.bx(item_x, row_y + 1, 142, 28, 6, t.inner);
            }
            c.text(
                item_x + 8,
                row_y + 20,
                name,
                13.0,
                if selected { Bold } else { Regular },
                t.fg,
                130,
            );
            c.hit(item_x, row_y, 142, row_height as u32, Action::SetLanguage(index));
        }
    }
    button(
        c,
        t,
        (x + 28, top + 430, 300),
        "Rétablir les valeurs par défaut",
        false,
        Some(Action::ResetAppearance),
    );
}

pub fn application_tab(c: &mut Canvas, app: &Backend, t: Theme, x: i32, top: i32, w: u32) {
    let column = w / 2 - 50;
    let lx = x + 28;
    c.text(
        lx,
        top + 42,
        &app.text("settings.about.title"),
        20.0,
        Bold,
        t.fg,
        column,
    );
    c.text(
        lx,
        top + 74,
        &format!(
            "PeaceEmu v{} · {}",
            env!("CARGO_PKG_VERSION"),
            app.text("status.experimental")
        ),
        16.0,
        Medium,
        t.fg,
        column,
    );
    let mut yy = top + 102;
    for key in [
        "about.development",
        "about.core_notice",
        "about.paths_saved",
    ] {
        yy += wrapped(c, lx, yy, &app.text(key), 14.0, t.dim, column, 3) * 21 + 8;
    }
    button(
        c,
        t,
        (lx, yy, 300),
        &app.text("settings.save"),
        false,
        Some(Action::SaveSettings),
    );
    c.text(
        lx,
        yy + 90,
        &app.text("ui.settings_page.017"),
        18.0,
        Bold,
        t.fg,
        column,
    );
    let mut yy = yy + 118;
    for key in ["ui.settings_page.020", "ui.settings_page.021"] {
        yy += wrapped(c, lx, yy, &app.text(key), 14.0, t.dim, column, 3) * 21 + 6;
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
        "Copier le diagnostic",
        true,
        Some(Action::CopyDiagnostics),
    );
}

/// Fenêtres modales : tant qu'elles sont ouvertes, les clics ne traversent pas.
pub fn dialogs(c: &mut Canvas, app: &Backend, t: Theme) {
    let m = Theme {
        fg: rgb(0xffffff),
        dim: rgb(0xaab4c0),
        inner: rgb(0x2b3541),
        ..t
    };
    let open = |c: &mut Canvas| {
        c.hits.clear();
        c.bx(0, 0, W, H, 0, rgba(0x000000, 160));
        c.bx(430, 270, 740, 360, 20, rgb(0x1b222b));
    };
    if let Some(message) = &app.import_warning {
        open(c);
        c.text(
            470,
            324,
            l(
                app,
                "Import : certains fichiers ont été refusés",
                "Import: some files were rejected",
            ),
            22.0,
            Bold,
            m.fg,
            660,
        );
        wrapped(c, 470, 366, message, 14.0, m.dim, 660, 8);
        button(
            c,
            m,
            (470, 560, 240),
            "OK",
            true,
            Some(Action::DismissWarning),
        );
    } else if app.confirm_uninstall {
        open(c);
        c.text(
            470,
            324,
            l(
                app,
                "Désinstaller Nintendo (NES) ?",
                "Uninstall Nintendo (NES)?",
            ),
            22.0,
            Bold,
            m.fg,
            660,
        );
        wrapped(c, 470, 372, l(app, "Seuls les fichiers du module seront supprimés. Vos ROM, sauvegardes et paramètres resteront intacts.", "Only module files will be removed. Your ROMs, saves and settings will remain untouched."), 16.0, m.dim, 660, 4);
        button(
            c,
            m,
            (470, 560, 240),
            "Annuler",
            false,
            Some(Action::CancelUninstall),
        );
        button(
            c,
            m,
            (730, 560, 300),
            l(app, "Confirmer la désinstallation", "Confirm uninstall"),
            true,
            Some(Action::Uninstall),
        );
    } else if app.updates.prompt {
        open(c);
        let version = app.updates.available().unwrap_or("?");
        c.text(
            470,
            324,
            l(app, "Mise à jour disponible", "Update available"),
            22.0,
            Bold,
            m.fg,
            660,
        );
        c.text(
            470,
            372,
            &if app.english() {
                format!("PeaceEmu {version} is available.")
            } else {
                format!("PeaceEmu {version} est disponible.")
            },
            17.0,
            Medium,
            m.fg,
            660,
        );
        c.text(
            470,
            404,
            l(
                app,
                "Téléchargez et vérifiez la mise à jour avant son installation.",
                "The update will be downloaded and verified before installation.",
            ),
            15.0,
            Regular,
            m.dim,
            660,
        );
        c.text(
            470,
            450,
            if app.english() {
                &app.updates.status.1
            } else {
                &app.updates.status.0
            },
            14.0,
            Regular,
            m.dim,
            660,
        );
        let downloading = app.updates.busy();
        let label = if downloading {
            l(app, "Téléchargement…", "Downloading…")
        } else {
            l(app, "Installer maintenant", "Install now")
        };
        button(
            c,
            m,
            (470, 560, 260),
            label,
            true,
            (!downloading).then_some(Action::InstallNow),
        );
        button(
            c,
            m,
            (750, 560, 200),
            "Plus tard",
            false,
            Some(Action::DismissUpdate),
        );
    }
}
