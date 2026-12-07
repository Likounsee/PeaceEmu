//! Page Systèmes / modules.

#![allow(unused_imports)]

use super::*;

pub fn systems(c: &mut Canvas, app: &Backend, t: Theme) {
    let (x, w, y) = (t.x, t.w, t.y);
    header(
        c,
        t,
        "Systèmes et modules",
        l(
            app,
            "Installez les modules ici : ils seront ensuite lancés directement depuis la Bibliothèque.",
            "Install modules here, then launch their games directly from the Library.",
        ),
    );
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

    c.bx(x, y + 150, w, 570, 18, t.card);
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

    let nes_available = crate::nes_module_manager::available_module_ids()
        .iter()
        .any(|id| id == "nes");
    let gba_available = crate::gba_module_manager::available_module_ids()
        .iter()
        .any(|id| id == "gba");
    let card_width = (w - 60) / 2;

    module_card(
        c,
        app,
        t,
        ModuleCard {
            x: x + 20,
            y: y + 168,
            width: card_width,
            title: "Nintendo Entertainment System",
            subtitle: "Module NES",
            installed: app.installed.as_ref(),
            version_prefix: "nes-module-",
            available: nes_available,
            install_action: Action::Install,
            uninstall_action: Action::Uninstall,
            bios_supported: false,
            bios_path: None,
        },
    );
    module_card(
        c,
        app,
        t,
        ModuleCard {
            x: x + 40 + card_width as i32,
            y: y + 168,
            width: card_width,
            title: "Game Boy / Color / Advance",
            subtitle: "Module GB · GBC · GBA",
            installed: app.installed_gba.as_ref(),
            version_prefix: "gba-module-",
            available: gba_available,
            install_action: Action::InstallGba,
            uninstall_action: Action::UninstallGba,
            bios_supported: true,
            bios_path: app.gba_bios.as_deref(),
        },
    );

    if let Some((percent, stage, detail)) = &app.progress {
        let progress_y = y + 410;
        c.bx(x + 20, progress_y, w - 40, 150, 16, t.inner);
        c.text(
            x + 44,
            progress_y + 34,
            l(app, "Installation du module", "Module installation"),
            17.0,
            Bold,
            t.fg,
            500,
        );
        c.text(
            x + w as i32 - 100,
            progress_y + 34,
            &format!("{percent} %"),
            17.0,
            Bold,
            t.fg,
            70,
        );
        c.bx(x + 44, progress_y + 52, w - 88, 12, 6, t.card);
        c.bx(
            x + 44,
            progress_y + 52,
            ((w - 88) * u32::from((*percent).min(100)) / 100).max(12),
            12,
            6,
            t.acc,
        );
        c.text(
            x + 44,
            progress_y + 88,
            stage_label(app, stage),
            14.0,
            Medium,
            t.fg,
            w - 90,
        );
        c.text(
            x + 44,
            progress_y + 112,
            detail,
            12.0,
            Regular,
            t.dim,
            w - 90,
        );
    } else {
        c.text(
            x + 28,
            y + 405,
            l(
                app,
                "Les modules sont installés séparément. Les ROM, sauvegardes et réglages restent gérés par PeaceEmu.",
                "Modules are installed separately. ROMs, saves and settings remain managed by PeaceEmu.",
            ),
            14.0,
            Regular,
            t.dim,
            w - 56,
        );
    }
}

struct ModuleCard<'a> {
    x: i32,
    y: i32,
    width: u32,
    title: &'a str,
    subtitle: &'a str,
    installed: Option<&'a std::path::PathBuf>,
    version_prefix: &'a str,
    available: bool,
    install_action: Action,
    uninstall_action: Action,
    bios_supported: bool,
    bios_path: Option<&'a std::path::Path>,
}

fn module_card(c: &mut Canvas, app: &Backend, t: Theme, card: ModuleCard<'_>) {
    let ModuleCard {
        x,
        y,
        width,
        title,
        subtitle,
        installed,
        version_prefix,
        available,
        install_action,
        uninstall_action,
        bios_supported,
        bios_path,
    } = card;
    c.bx(x, y, width, 220, 14, t.inner);
    c.bx(x + 16, y + 18, 54, 54, 12, t.card);
    c.text(x + 27, y + 52, "NI", 17.0, Bold, t.fg, 40);
    c.text(x + 84, y + 32, title, 18.0, Bold, t.fg, width - 330);
    c.text(x + 84, y + 56, subtitle, 13.0, Regular, t.dim, width - 330);

    let status = match installed {
        Some(path) => {
            let version = path
                .parent()
                .and_then(|parent| parent.file_name())
                .and_then(|name| name.to_str())
                .and_then(|name| name.strip_prefix(version_prefix))
                .unwrap_or("?");
            format!("{} · v{version}", l(app, "Installé", "Installed"))
        }
        None if available => l(app, "Disponible", "Available").to_owned(),
        None => l(
            app,
            "Indisponible sur cette plateforme",
            "Unavailable on this platform",
        )
        .to_owned(),
    };
    c.text(x + 84, y + 88, &status, 13.0, Medium, t.fg, width - 330);

    let idle = app.job_label().is_none();
    let install_label = app.job_label().unwrap_or(if installed.is_some() {
        l(app, "Mettre à jour", "Update")
    } else {
        l(app, "Installer", "Install")
    });
    let action_x = x + width as i32 - 214;
    button(
        c,
        t,
        (action_x, y + 18, 194),
        install_label,
        true,
        (idle && available).then_some(install_action),
    );
    if installed.is_some() {
        button(
            c,
            t,
            (action_x, y + 76, 194),
            l(app, "Désinstaller", "Uninstall"),
            false,
            idle.then_some(uninstall_action),
        );
    }
    if bios_supported {
        let bios_label = if bios_path.is_some() {
            l(app, "Remplacer le BIOS", "Replace BIOS")
        } else {
            l(app, "Importer le BIOS", "Import BIOS")
        };
        button(
            c,
            t,
            (action_x, y + 128, 194),
            bios_label,
            bios_path.is_some(),
            idle.then_some(Action::ImportGbaBios),
        );
        let status = if let Some(path) = bios_path {
            format!(
                "{} · {}",
                l(app, "BIOS configuré", "BIOS configured"),
                path.file_name().unwrap_or_default().to_string_lossy()
            )
        } else {
            l(
                app,
                "BIOS requis uniquement pour les jeux GBA (.gba/.agb). GB et GBC fonctionnent sans BIOS.",
                "BIOS required only for GBA (.gba/.agb) games. GB and GBC run without it.",
            )
            .to_owned()
        };
        c.text(x + 20, y + 190, &status, 12.0, Regular, t.dim, width - 40);
        if bios_path.is_some() {
            button(
                c,
                t,
                (x + 20, y + 128, 150),
                l(app, "Retirer le BIOS", "Remove BIOS"),
                false,
                idle.then_some(Action::RemoveGbaBios),
            );
        }
    } else {
        c.text(
            x + 20,
            y + 190,
            l(
                app,
                "Lancement depuis la Bibliothèque",
                "Launch from the Library",
            ),
            12.0,
            Regular,
            t.dim,
            width - 40,
        );
    }
}

pub(crate) fn stage_label<'a>(app: &Backend, stage: &str) -> &'a str {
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
