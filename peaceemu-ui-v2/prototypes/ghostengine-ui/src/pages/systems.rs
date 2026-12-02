//! Page Systèmes / modules.

#![allow(unused_imports)]

use super::*;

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
