//! Mises à jour : réutilise le vérificateur officiel de PeaceEmu (`update.rs`).

use crate::update::{self, UpdateManifest};
use std::path::PathBuf;
use std::sync::mpsc::{self, Receiver, TryRecvError};

#[derive(Default)]
pub struct Updates {
    check: Option<Receiver<Result<UpdateManifest, String>>>,
    download: Option<Receiver<Result<PathBuf, String>>>,
    pub manifest: Option<UpdateManifest>,
    pub staged: Option<PathBuf>,
    /// (français, anglais)
    pub status: (String, String),
    pub prompt: bool,
}

impl Updates {
    fn set(&mut self, fr: impl Into<String>, en: impl Into<String>) {
        self.status = (fr.into(), en.into());
    }

    pub fn busy(&self) -> bool {
        self.check.is_some() || self.download.is_some()
    }

    pub fn available(&self) -> Option<&str> {
        self.manifest
            .as_ref()
            .map(|m| m.version.as_str())
            .filter(|v| update::is_newer_version(v, env!("CARGO_PKG_VERSION")))
    }

    pub fn start_check(&mut self) {
        if self.busy() {
            return;
        }
        let (sender, receiver) = mpsc::channel();
        std::thread::spawn(move || {
            let _ = sender.send(update::fetch_manifest());
        });
        self.check = Some(receiver);
        self.set(
            "Vérification de la version officielle…",
            "Checking the official version…",
        );
    }

    pub fn start_download(&mut self) {
        if self.busy() || self.available().is_none() {
            return;
        }
        let Some(manifest) = &self.manifest else {
            return;
        };
        let Some(download) = manifest.download_for_current_platform().cloned() else {
            self.set(
                "Aucun téléchargement pour cette plateforme.",
                "No download for this platform.",
            );
            return;
        };
        let version = manifest.version.clone();
        let (sender, receiver) = mpsc::channel();
        std::thread::spawn(move || {
            let _ = sender.send(update::download_and_verify(&download, &version));
        });
        self.download = Some(receiver);
        self.set(
            "Téléchargement et vérification…",
            "Downloading and verifying…",
        );
    }

    /// Vrai si l'installateur est lancé : l'application doit alors se fermer.
    pub fn install(&mut self) -> bool {
        let (Some(path), Some(download)) = (
            self.staged.clone(),
            self.manifest
                .as_ref()
                .and_then(|m| m.download_for_current_platform())
                .cloned(),
        ) else {
            return false;
        };
        #[cfg(target_os = "windows")]
        {
            match update::launch_verified_windows_installer(
                &path,
                download.size_bytes,
                &download.sha256,
            ) {
                Ok(()) => return true,
                Err(e) => self.set(
                    format!("Installation impossible : {e}"),
                    format!("Could not install: {e}"),
                ),
            }
        }
        #[cfg(not(target_os = "windows"))]
        {
            let _ = (path, download);
            self.set(
                "Installation automatique disponible sous Windows uniquement.",
                "Automatic installation is Windows only.",
            );
        }
        false
    }

    pub fn tick(&mut self) -> bool {
        let mut changed = false;
        if let Some(receiver) = &self.check {
            let result = match receiver.try_recv() {
                Ok(result) => Some(result),
                Err(TryRecvError::Empty) => None,
                Err(TryRecvError::Disconnected) => Some(Err("interruption".to_owned())),
            };
            if let Some(result) = result {
                self.check = None;
                changed = true;
                match result {
                    Ok(manifest) => {
                        let version = manifest.version.clone();
                        self.manifest = Some(manifest);
                        self.staged = None;
                        if self.available().is_some() {
                            // fenêtre de mise à jour : Windows seulement, comme l'application actuelle
                            self.prompt = cfg!(windows);
                            self.set(
                                format!("PeaceEmu {version} est disponible."),
                                format!("PeaceEmu {version} is available."),
                            );
                        } else {
                            self.set("PeaceEmu est à jour.", "PeaceEmu is up to date.");
                        }
                    }
                    Err(e) => self.set(
                        format!("Échec de la vérification : {e}"),
                        format!("Update check failed: {e}"),
                    ),
                }
            }
        }
        if let Some(receiver) = &self.download {
            let result = match receiver.try_recv() {
                Ok(result) => Some(result),
                Err(TryRecvError::Empty) => None,
                Err(TryRecvError::Disconnected) => Some(Err("interruption".to_owned())),
            };
            if let Some(result) = result {
                self.download = None;
                changed = true;
                match result {
                    Ok(path) => {
                        self.staged = Some(path);
                        self.set(
                            "Mise à jour vérifiée, prête à installer.",
                            "Update verified and ready to install.",
                        );
                    }
                    Err(e) => self.set(
                        format!("Échec du téléchargement : {e}"),
                        format!("Download failed: {e}"),
                    ),
                }
            }
        }
        changed
    }
}
