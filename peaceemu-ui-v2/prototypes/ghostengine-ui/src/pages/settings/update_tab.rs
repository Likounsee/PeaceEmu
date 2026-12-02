//! Onglet Mises à jour.

#![allow(unused_imports)]

use super::super::*;

pub(crate) fn updates_tab(c: &mut Canvas, app: &Backend, t: Theme, x: i32, top: i32, w: u32) {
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
