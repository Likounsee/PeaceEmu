//! Fenêtres modales.

#![allow(unused_imports)]

use super::*;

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
    } else if let (true, Some(game)) = (app.editing, app.current()) {
        open(c);
        c.text(
            470,
            324,
            l(app, "Modifier le jeu", "Edit game"),
            22.0,
            Bold,
            m.fg,
            660,
        );
        c.text(
            470,
            366,
            l(app, "Nom affiché", "Display name"),
            14.0,
            Medium,
            m.dim,
            300,
        );
        c.bx(470, 378, 440, 44, 10, m.inner);
        c.text(486, 407, &format!("{}|", app.edit), 17.0, Medium, m.fg, 410);
        button(
            c,
            m,
            (920, 380, 210),
            l(app, "Nom d'origine", "Original name"),
            false,
            app.has_custom_name(&game.path).then_some(Action::ResetName),
        );
        c.text(
            470,
            462,
            l(app, "Jaquette", "Cover"),
            14.0,
            Medium,
            m.dim,
            300,
        );
        c.cover(
            (470, 474, 112, 72),
            app.covers.get(&game.path).map(|p| p.as_path()),
            &game.title,
        );
        button(
            c,
            m,
            (600, 480, 230),
            l(app, "Choisir une image…", "Choose an image…"),
            false,
            Some(Action::Cover),
        );
        button(
            c,
            m,
            (846, 480, 284),
            l(app, "Retirer la jaquette", "Remove cover"),
            false,
            app.covers
                .contains_key(&game.path)
                .then_some(Action::RemoveCover),
        );
        button(
            c,
            m,
            (470, 566, 240),
            l(app, "Annuler", "Cancel"),
            false,
            Some(Action::CancelEdit),
        );
        button(
            c,
            m,
            (730, 566, 300),
            l(app, "Enregistrer", "Save"),
            true,
            Some(Action::SaveEdit),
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
