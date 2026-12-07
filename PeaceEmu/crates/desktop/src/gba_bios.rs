//! Import and local storage for a player-supplied Game Boy Advance BIOS.
#![forbid(unsafe_code)]

use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};

pub(crate) const BIOS_SIZE: u64 = 16 * 1024;

fn destination(config: &Path) -> Result<PathBuf, String> {
    let root = config
        .parent()
        .ok_or_else(|| "Dossier de configuration invalide.".to_owned())?;
    Ok(root.join("firmware").join("gba").join("bios.bin"))
}

pub(crate) fn configured_path(config: Option<&Path>) -> Option<PathBuf> {
    let path = destination(config?).ok()?;
    let metadata = fs::symlink_metadata(&path).ok()?;
    (metadata.file_type().is_file() && metadata.len() == BIOS_SIZE).then_some(path)
}

pub(crate) fn import(source: &Path, config: &Path) -> Result<PathBuf, String> {
    let metadata = fs::metadata(source)
        .map_err(|e| format!("Impossible de lire le BIOS sélectionné : {e}"))?;
    if !metadata.is_file() || metadata.len() != BIOS_SIZE {
        return Err(
            "BIOS GBA invalide : le fichier doit être un fichier régulier de 16 Kio.".into(),
        );
    }
    let bytes = fs::read(source).map_err(|e| format!("Impossible de lire le BIOS : {e}"))?;
    if bytes.len() as u64 != BIOS_SIZE {
        return Err("BIOS GBA invalide : 16 384 octets sont requis.".into());
    }

    let target = destination(config)?;
    let parent = target
        .parent()
        .ok_or_else(|| "Dossier BIOS invalide.".to_owned())?;
    fs::create_dir_all(parent).map_err(|e| format!("Impossible de créer le dossier BIOS : {e}"))?;
    match fs::symlink_metadata(&target) {
        Ok(meta) if !meta.file_type().is_file() => {
            return Err("Le chemin du BIOS existant n'est pas un fichier régulier.".into());
        }
        Ok(_) => {}
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
        Err(error) => return Err(format!("Impossible d'inspecter le BIOS existant : {error}")),
    }

    let nonce = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_err(|e| e.to_string())?
        .as_nanos();
    let temporary = parent.join(format!("bios.tmp-{}-{nonce}", std::process::id()));
    let write_result = (|| {
        let mut file = OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&temporary)?;
        file.write_all(&bytes)?;
        file.sync_all()
    })();
    if let Err(error) = write_result {
        let _ = fs::remove_file(&temporary);
        return Err(format!("Impossible d'enregistrer le BIOS : {error}"));
    }

    if target.exists() {
        fs::remove_file(&target).map_err(|e| {
            let _ = fs::remove_file(&temporary);
            format!("Impossible de remplacer le BIOS existant : {e}")
        })?;
    }
    if let Err(error) = fs::rename(&temporary, &target) {
        let _ = fs::remove_file(&temporary);
        return Err(format!(
            "Impossible de finaliser l'import du BIOS : {error}"
        ));
    }
    Ok(target)
}

pub(crate) fn remove(config: &Path) -> Result<(), String> {
    let path = destination(config)?;
    match fs::symlink_metadata(&path) {
        Ok(metadata) if metadata.file_type().is_file() => {
            fs::remove_file(path).map_err(|e| format!("Impossible de supprimer le BIOS : {e}"))
        }
        Ok(_) => Err("Le chemin du BIOS n'est pas un fichier régulier.".into()),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(error) => Err(format!("Impossible d'inspecter le BIOS : {error}")),
    }
}

#[cfg(test)]
mod tests {
    use super::{configured_path, import, BIOS_SIZE};
    use std::fs;
    use std::path::PathBuf;

    fn temp_root() -> PathBuf {
        let nonce = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        std::env::temp_dir().join(format!("peaceemu-gba-bios-{}-{nonce}", std::process::id()))
    }

    #[test]
    fn imports_only_exactly_sized_bios_and_stores_a_private_copy() {
        let root = temp_root();
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(&root).unwrap();
        let config = root.join("desktop.conf");
        let source = root.join("source.bin");
        fs::write(&source, vec![0x5a; BIOS_SIZE as usize]).unwrap();
        let stored = import(&source, &config).unwrap();
        assert_eq!(fs::metadata(&stored).unwrap().len(), BIOS_SIZE);
        assert_eq!(configured_path(Some(&config)), Some(stored.clone()));
        fs::remove_file(&source).unwrap();
        assert!(stored.is_file());
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn rejects_wrong_bios_sizes() {
        let root = temp_root();
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(&root).unwrap();
        let config = root.join("desktop.conf");
        let source = root.join("wrong.bin");
        fs::write(&source, [0u8; 1024]).unwrap();
        assert!(import(&source, &config).is_err());
        let _ = fs::remove_dir_all(root);
    }
}
