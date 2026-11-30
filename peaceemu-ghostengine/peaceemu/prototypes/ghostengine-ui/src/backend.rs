//! État de l'application : tout passe par le code réel de PeaceEmu.

use crate::key_bindings::KeyBindings;
use crate::{game_covers, game_names, nes_module_manager as nes, preferences, validation_history};
use emulation_core::module_management::ModuleId;
use emulation_core::module_state_store::{default_user_state_path, ModuleStateStore};
use emulation_core::host_runtime::{HostRuntime, HostRuntimeConfig};
use ghostengine::{InputState, TextInputEvent};
use host_app::controller::ApplicationController;
use host_app::library::{ContentAvailability, ContentValidation};
use std::collections::{HashMap, HashSet};
use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::mpsc::{self, Receiver, TryRecvError};
use std::time::{Duration, Instant};

const MAX_CONTENT_BYTES: u64 = 32 * 1024 * 1024;
pub const ACCENTS: [[u8; 3]; 4] = [[47, 227, 160], [0, 202, 240], [155, 135, 245], [245, 158, 91]];
/// Actions NES remappables (index dans `key_bindings::ACTIONS`).
pub const NES_ACTIONS: [usize; 8] = [0, 1, 2, 3, 4, 5, 8, 9];

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Page { Home, Library, Game, Sessions, Systems, Settings }

#[derive(Clone, Copy, Debug)]
pub enum Action {
    Go(Page), Style(usize), Tab(usize), Filter(usize), Select(usize), Scroll(i32),
    Search, ClearSearch, Import, Remove, Rename, Cover, Play,
    Session(usize, &'static str), CloseAll, Install, Uninstall,
    Capture(usize), ResetKeys, Accent(usize), Dark(bool), TurboSpeed, TurboMute, CopyDiagnostics,
}

#[derive(Clone, Copy, PartialEq)]
pub enum Typing { None, Search, Rename }

pub struct Game {
    pub path: PathBuf,
    pub title: String,
    pub console: String,
    pub size: u64,
    pub available: bool,
    pub validation: String,
}

pub struct Session {
    pub path: PathBuf,
    pub paused: bool,
    child: Child,
    commands: ChildStdin,
    events: Receiver<String>,
    quit_at: Option<Instant>,
}

enum Job {
    Install(Receiver<Progress>),
    Uninstall(Receiver<Progress>),
}
enum Progress {
    Step(String),
    Done(Result<String, String>),
}

pub struct Backend {
    controller: ApplicationController,
    config: Option<PathBuf>,
    /// faux si les préférences existantes sont illisibles : on ne les écrase jamais
    can_save: bool,
    /// chemins absents au démarrage, conservés pour ne rien perdre
    missing: Vec<PathBuf>,
    validated: HashSet<PathBuf>,
    names: HashMap<PathBuf, String>,
    pub covers: HashMap<PathBuf, PathBuf>,
    keys: KeyBindings,
    pub games: Vec<Game>,
    pub sessions: Vec<Session>,
    job: Option<Job>,
    pub installed: Option<PathBuf>,
    pub page: Page,
    pub style: usize,
    pub tab: usize,
    pub filter: usize,
    pub selected: Option<PathBuf>,
    pub scroll: usize,
    pub search: String,
    pub typing: Typing,
    pub edit: String,
    pub capture: Option<usize>,
    pub confirm_remove: bool,
    pub confirm_uninstall: bool,
    pub dark: bool,
    pub accent: [u8; 3],
    pub language: String,
    pub turbo_speed: f32,
    pub turbo_mute: bool,
    pub message: String,
    pub copy_request: Option<String>,
}

fn style_path(config: &Path) -> PathBuf {
    config.with_file_name("ghostengine-style.txt")
}

fn console_of(extension: &str) -> String {
    match extension.to_ascii_lowercase().as_str() {
        "nes" => "NES".into(),
        "gb" => "Game Boy".into(),
        "gbc" => "Game Boy Color".into(),
        _ => "Autre".into(),
    }
}

impl Backend {
    pub fn new(config: Option<PathBuf>) -> Self {
        let host = HostRuntime::new(HostRuntimeConfig::default()).expect("configuration d'hôte par défaut");
        let mut app = Self {
            controller: ApplicationController::new(host),
            validated: config.as_deref().map(validation_history::load).unwrap_or_default(),
            names: config.as_deref().map(game_names::load).unwrap_or_default(),
            covers: config.as_deref().map(game_covers::load).unwrap_or_default(),
            keys: KeyBindings::load(config.as_deref(), "nes"),
            can_save: config.is_some(),
            config,
            missing: vec![],
            games: vec![],
            sessions: vec![],
            job: None,
            installed: nes::installed_executable_path(),
            page: Page::Home,
            style: 1,
            tab: 0,
            filter: 0,
            selected: None,
            scroll: 0,
            search: String::new(),
            typing: Typing::None,
            edit: String::new(),
            capture: None,
            confirm_remove: false,
            confirm_uninstall: false,
            dark: true,
            accent: ACCENTS[0],
            language: preferences::system_language(),
            turbo_speed: 4.0,
            turbo_mute: false,
            message: String::new(),
            copy_request: None,
        };
        let Some(path) = app.config.clone() else {
            app.message = "Aucun dossier de configuration : rien ne sera enregistré.".into();
            return app;
        };
        if let Some(style) = std::fs::read_to_string(style_path(&path)).ok().and_then(|s| s.trim().parse::<usize>().ok()) {
            app.style = style.min(2);
        }
        match preferences::load_preferences(&path) {
            Ok(Some(saved)) => {
                app.dark = saved.dark_mode;
                app.accent = saved.accent_rgb;
                app.language = saved.language;
                app.turbo_speed = saved.turbo_speed.clamp(0.5, 4.0);
                app.turbo_mute = saved.turbo_mute_audio;
                for game in saved.paths {
                    if app.controller.import_content(&game, MAX_CONTENT_BYTES).is_err() {
                        app.missing.push(game);
                    }
                }
                if !app.missing.is_empty() {
                    app.message = format!("{} fichier(s) introuvable(s) ou invalide(s) : conservés dans la configuration.", app.missing.len());
                }
            }
            Ok(None) => {}
            Err(error) => {
                app.can_save = false;
                app.message = format!("Préférences illisibles ({error}). Elles ne seront pas modifiées.");
            }
        }
        app.refresh();
        app
    }

    fn refresh(&mut self) {
        self.games = self.controller.library().entries().map(|entry| {
            let path = entry.path().to_path_buf();
            let extension = path.extension().and_then(|e| e.to_str()).unwrap_or("");
            let validation = match entry.validation() {
                ContentValidation::Rejected(reason) => format!("Refusée : {reason}"),
                ContentValidation::Accepted => "Acceptée au dernier lancement".into(),
                ContentValidation::Pending if self.validated.contains(&path) => "Acceptée au dernier lancement".into(),
                ContentValidation::Pending => "En attente jusqu'au lancement".into(),
            };
            Game {
                title: self.names.get(&path).cloned().unwrap_or_else(|| entry.title().to_owned()),
                console: console_of(extension),
                size: entry.size_bytes(),
                available: entry.availability() == ContentAvailability::Available,
                validation,
                path,
            }
        }).collect();
        self.games.sort_by_key(|g| (g.console.clone(), g.title.to_lowercase()));
        if !self.games.iter().any(|g| Some(&g.path) == self.selected.as_ref()) {
            self.selected = self.games.first().map(|g| g.path.clone());
        }
    }

    pub fn consoles(&self) -> Vec<String> {
        let mut list = vec!["Toutes".to_owned()];
        for game in &self.games {
            if !list.contains(&game.console) {
                list.push(game.console.clone());
            }
        }
        list
    }

    /// Index des jeux visibles, groupés par console.
    pub fn visible(&self) -> Vec<usize> {
        let consoles = self.consoles();
        let wanted = consoles.get(self.filter).filter(|_| self.filter > 0);
        let needle = self.search.to_lowercase();
        (0..self.games.len()).filter(|&i| {
            let game = &self.games[i];
            wanted.map_or(true, |c| *c == game.console)
                && (needle.is_empty()
                    || game.title.to_lowercase().contains(&needle)
                    || game.path.to_string_lossy().to_lowercase().contains(&needle))
        }).collect()
    }

    pub fn current(&self) -> Option<&Game> {
        self.games.iter().find(|g| Some(&g.path) == self.selected.as_ref())
    }

    pub fn title_of(&self, path: &Path) -> String {
        self.games.iter().find(|g| g.path == path).map(|g| g.title.clone())
            .unwrap_or_else(|| path.file_stem().unwrap_or_default().to_string_lossy().into_owned())
    }

    pub fn key_label(&self, action: usize) -> String {
        self.keys.display_label(action, true)
    }

    fn save(&mut self) {
        let Some(path) = self.config.clone().filter(|_| self.can_save) else {
            self.message = "Préférences non enregistrées (configuration indisponible ou illisible).".into();
            return;
        };
        let mut paths: Vec<PathBuf> = self.controller.library().entries().map(|e| e.path().to_path_buf()).collect();
        paths.extend(self.missing.iter().cloned());
        let options = preferences::PreferenceWriteOptions {
            language: &self.language,
            turbo_speed: self.turbo_speed,
            turbo_mute_audio: self.turbo_mute,
        };
        if let Err(error) = preferences::write_preferences_with_language_turbo_and_audio(&path, self.dark, 1.0, self.accent, options, &paths) {
            self.message = format!("Impossible d'enregistrer : {error}");
        }
    }

    pub fn apply(&mut self, action: Action) {
        if !matches!(action, Action::Remove) { self.confirm_remove = false; }
        if !matches!(action, Action::Uninstall) { self.confirm_uninstall = false; }
        if !matches!(action, Action::Scroll(_)) {
            self.typing = Typing::None;
            self.capture = None;
        }
        match action {
            Action::Go(page) => { self.page = page; self.scroll = 0; }
            Action::Style(style) => {
                self.style = style;
                if let Some(config) = &self.config {
                    let target = style_path(config);
                    let result = target.parent().map_or(Ok(()), std::fs::create_dir_all)
                        .and_then(|()| std::fs::write(&target, style.to_string()));
                    if let Err(error) = result { self.message = format!("Style non enregistré : {error}"); }
                }
            }
            Action::Tab(tab) => self.tab = tab,
            Action::Filter(filter) => { self.filter = filter; self.page = Page::Library; self.scroll = 0; }
            Action::Select(index) => self.selected = self.games.get(index).map(|g| g.path.clone()),
            Action::Scroll(direction) => {
                if self.page == Page::Library {
                    let rows = self.visible().len().div_ceil(4);
                    self.scroll = if direction > 0 { (self.scroll + 1).min(rows.saturating_sub(2)) } else { self.scroll.saturating_sub(1) };
                }
            }
            Action::Search => { self.typing = Typing::Search; self.page = Page::Library; }
            Action::ClearSearch => { self.search.clear(); self.scroll = 0; }
            Action::Import => self.import(),
            Action::Remove => self.remove(),
            Action::Rename => {
                if let Some(title) = self.current().map(|g| g.title.clone()) {
                    self.edit = title;
                    self.typing = Typing::Rename;
                }
            }
            Action::Cover => self.choose_cover(),
            Action::Play => self.play(),
            Action::Session(index, command) => {
                if let Some(session) = self.sessions.get_mut(index) {
                    let result = writeln!(session.commands, "{command}").and_then(|()| session.commands.flush());
                    match result {
                        Ok(()) if command == "QUIT" => session.quit_at = Some(Instant::now()),
                        Ok(()) => {}
                        Err(error) => self.message = format!("Commande non envoyée au module : {error}"),
                    }
                }
            }
            Action::CloseAll => for index in 0..self.sessions.len() { self.apply(Action::Session(index, "QUIT")); },
            Action::Install => self.install(),
            Action::Uninstall => self.uninstall(),
            Action::Capture(index) => self.capture = Some(index),
            Action::ResetKeys => { self.keys.reset(); self.save_keys(); }
            Action::Accent(i) => { self.accent = ACCENTS[i]; self.save(); }
            Action::Dark(dark) => { self.dark = dark; self.save(); self.apply(Action::Style(if dark { 1 } else { 2 })); }
            Action::TurboSpeed => {
                self.turbo_speed = if self.turbo_speed >= 4.0 { 0.5 } else { (self.turbo_speed + 0.5).min(4.0) };
                self.broadcast(&format!("TURBO_SPEED {:.1}", self.turbo_speed));
                self.save();
            }
            Action::TurboMute => {
                self.turbo_mute = !self.turbo_mute;
                self.broadcast(&format!("TURBO_MUTE_AUDIO {}", u8::from(self.turbo_mute)));
                self.save();
            }
            Action::CopyDiagnostics => {
                self.copy_request = Some(format!(
                    "PeaceEmu {}\nPlateforme : {} / {}\nJeux : {}\nSessions : {}\nModule NES : {}\nConfiguration : {:?}\nDernier message : {}",
                    env!("CARGO_PKG_VERSION"), std::env::consts::OS, std::env::consts::ARCH,
                    self.games.len(), self.sessions.len(),
                    if self.installed.is_some() { "installé" } else { "absent" },
                    self.config, self.message));
            }
        }
    }

    fn import(&mut self) {
        let Some(files) = rfd::FileDialog::new().add_filter("Jeux", &["nes", "gb", "gbc"]).pick_files() else { return };
        let (mut added, mut errors) = (0, vec![]);
        for file in files {
            match self.controller.import_content(&file, MAX_CONTENT_BYTES) {
                Ok(entry) => {
                    let path = entry.path().to_path_buf();
                    self.missing.retain(|m| *m != path);
                    self.selected = Some(path);
                    added += 1;
                }
                Err(error) => errors.push(error.to_string()),
            }
        }
        self.message = match errors.first() {
            None => format!("{added} jeu(x) importé(s)."),
            Some(first) => format!("{added} importé(s), {} refusé(s) : {first}", errors.len()),
        };
        self.refresh();
        self.save();
    }

    fn remove(&mut self) {
        let Some(path) = self.selected.clone() else { return };
        if !self.confirm_remove {
            self.confirm_remove = true;
            return;
        }
        self.confirm_remove = false;
        match self.controller.forget_content(&path) {
            Ok(_) => {
                self.message = "Jeu retiré de la bibliothèque (le fichier est conservé).".into();
                self.refresh();
                self.save();
            }
            Err(error) => self.message = error.to_string(),
        }
    }

    fn choose_cover(&mut self) {
        let (Some(config), Some(game)) = (self.config.clone(), self.selected.clone()) else { return };
        let Some(image) = rfd::FileDialog::new().add_filter("Images", &["png", "jpg", "jpeg", "webp"]).pick_file() else { return };
        let result = game_covers::import_local(&config, &image).and_then(|stored| {
            self.covers.insert(game, stored);
            game_covers::persist(&config, &self.covers).map_err(|e| e.to_string())
        });
        self.message = match result { Ok(()) => "Jaquette enregistrée.".into(), Err(e) => e };
    }

    fn play(&mut self) {
        let Some(path) = self.selected.clone() else {
            self.message = "Sélectionne d'abord un jeu.".into();
            return;
        };
        if !path.extension().is_some_and(|e| e.eq_ignore_ascii_case("nes")) {
            self.message = "Aucun cœur disponible pour ce format : seul le module NES existe.".into();
            return;
        }
        if !path.is_file() {
            self.message = "Fichier introuvable.".into();
            return;
        }
        if self.sessions.iter().any(|s| s.path == path) {
            self.page = Page::Sessions;
            self.message = "Ce jeu est déjà ouvert.".into();
            return;
        }
        let Some(executable) = nes::installed_executable_path() else {
            self.page = Page::Systems;
            self.message = "Installe d'abord le module NES.".into();
            return;
        };
        let codes = self.keys.nes_virtual_key_codes().map(|c| c.to_string()).join(",");
        let mut command = Command::new(executable);
        command.arg(&path).arg("--keys").arg(codes);
        if let Ok(host) = std::env::current_exe() {
            command.arg("--host-executable").arg(host);
        }
        let spawned = command.stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null()).spawn();
        match spawned {
            Ok(mut child) => {
                let (Some(commands), Some(output)) = (child.stdin.take(), child.stdout.take()) else {
                    let _ = child.kill();
                    let _ = child.wait();
                    self.message = "Canal de communication avec le module indisponible.".into();
                    return;
                };
                let (sender, events) = mpsc::channel();
                std::thread::spawn(move || {
                    for line in BufReader::new(output).lines() {
                        let Ok(line) = line else { break };
                        if line.len() <= 2048 && sender.send(line).is_err() { break; }
                    }
                });
                self.sessions.push(Session { path: path.clone(), paused: false, child, commands, events, quit_at: None });
                let index = self.sessions.len() - 1;
                self.apply(Action::Session(index, if self.turbo_mute { "TURBO_MUTE_AUDIO 1" } else { "TURBO_MUTE_AUDIO 0" }));
                let speed = format!("TURBO_SPEED {:.1}", self.turbo_speed);
                self.broadcast(&speed);
                self.controller.library_mut().record_validation(&path, ContentValidation::Accepted);
                self.validated.insert(path);
                if let Err(error) = validation_history::save(self.config.as_deref(), &self.validated) {
                    self.message = format!("Historique non enregistré : {error}");
                } else {
                    self.message = "Module NES démarré.".into();
                }
                self.page = Page::Game;
                self.refresh();
            }
            Err(error) => {
                self.controller.library_mut().record_validation(&path, ContentValidation::Rejected(error.to_string()));
                self.validated.remove(&path);
                let _ = validation_history::save(self.config.as_deref(), &self.validated);
                self.message = format!("Impossible de démarrer le module NES : {error}");
                self.refresh();
            }
        }
    }

    fn broadcast(&mut self, command: &str) {
        for session in &mut self.sessions {
            if let Err(error) = writeln!(session.commands, "{command}").and_then(|()| session.commands.flush()) {
                self.message = format!("Réglage non transmis au module : {error}");
            }
        }
    }

    fn install(&mut self) {
        if self.job.is_some() { return; }
        let (sender, receiver) = mpsc::channel();
        std::thread::spawn(move || {
            let progress = sender.clone();
            let result = nes::install_latest(move |p| {
                let _ = progress.send(Progress::Step(format!("{} % · {}", p.percent, p.stage)));
            });
            let result = result.and_then(|path| {
                let version = path.parent().and_then(|p| p.file_name()).and_then(|n| n.to_str())
                    .and_then(|n| n.strip_prefix("nes-module-"));
                record_module(version)?;
                Ok("Module NES installé.".to_owned())
            });
            let _ = sender.send(Progress::Done(result));
        });
        self.job = Some(Job::Install(receiver));
        self.message = "Installation du module NES…".into();
    }

    fn uninstall(&mut self) {
        if self.job.is_some() { return; }
        if !self.sessions.is_empty() {
            self.message = "Ferme les jeux avant de désinstaller le module.".into();
            return;
        }
        if !self.confirm_uninstall {
            self.confirm_uninstall = true;
            return;
        }
        self.confirm_uninstall = false;
        let (sender, receiver) = mpsc::channel();
        std::thread::spawn(move || {
            let result = nes::uninstall_all().and_then(|_| {
                record_module(None)?;
                Ok("Module NES désinstallé.".to_owned())
            });
            let _ = sender.send(Progress::Done(result));
        });
        self.job = Some(Job::Uninstall(receiver));
    }

    pub fn job_label(&self) -> Option<&'static str> {
        self.job.as_ref().map(|job| match job { Job::Install(_) => "Installation…", Job::Uninstall(_) => "Désinstallation…" })
    }

    pub fn busy(&self) -> bool {
        self.job.is_some() || !self.sessions.is_empty()
    }

    /// Lit les messages des modules et des tâches ; vrai s'il faut redessiner.
    pub fn tick(&mut self) -> bool {
        let mut changed = false;
        for session in &mut self.sessions {
            while let Ok(event) = session.events.try_recv() {
                changed = true;
                match event.as_str() {
                    "EVENT|STATE|PAUSED" => session.paused = true,
                    "EVENT|STATE|RUNNING" => session.paused = false,
                    other => self.message = format!("Module NES : {}", other.trim_start_matches("EVENT|").replace('|', ": ")),
                }
            }
            if session.quit_at.is_some_and(|t| t.elapsed() > Duration::from_secs(3)) {
                let _ = session.child.kill();
            }
        }
        let before = self.sessions.len();
        self.sessions.retain_mut(|s| !matches!(s.child.try_wait(), Ok(Some(_))));
        changed |= before != self.sessions.len();
        let mut finished = false;
        if let Some(Job::Install(receiver) | Job::Uninstall(receiver)) = &self.job {
            loop {
                match receiver.try_recv() {
                    Ok(Progress::Step(step)) => { self.message = step; changed = true; }
                    Ok(Progress::Done(result)) => {
                        self.message = result.unwrap_or_else(|e| format!("Échec : {e}"));
                        finished = true;
                        break;
                    }
                    Err(TryRecvError::Empty) => break,
                    Err(TryRecvError::Disconnected) => {
                        self.message = "La tâche s'est interrompue.".into();
                        finished = true;
                        break;
                    }
                }
            }
        }
        if finished {
            self.job = None;
            self.installed = nes::installed_executable_path();
            changed = true;
        }
        changed
    }

    pub fn keyboard(&mut self, input: &InputState) {
        if let Some(action) = self.capture {
            if input.escape_down { self.capture = None; return; }
            if let Some(key) = pressed_key(input) {
                match self.keys.assign_or_swap(action, key) {
                    Ok(_) => { self.capture = None; self.save_keys(); }
                    Err(_) => self.message = "Cette touche n'est pas prise en charge.".into(),
                }
            }
            return;
        }
        if self.typing == Typing::None { return; }
        let renaming = self.typing == Typing::Rename;
        let field = if renaming { &mut self.edit } else { &mut self.search };
        for event in &input.text_events {
            if let TextInputEvent::Insert(text) | TextInputEvent::CompositionCommit(text) = event {
                for c in text.chars().filter(|c| !c.is_control()) {
                    if field.chars().count() < 120 { field.push(c); }
                }
            }
        }
        if input.backspace_pressed { field.pop(); }
        if !renaming { self.scroll = 0; }
        if input.escape_down { self.typing = Typing::None; }
        if input.enter_pressed {
            if renaming {
                if let (Some(config), Some(path)) = (self.config.clone(), self.selected.clone()) {
                    let name = self.edit.trim().to_owned();
                    if name.is_empty() { self.names.remove(&path); } else { self.names.insert(path, name); }
                    if let Err(error) = game_names::persist(&config, &self.names) {
                        self.message = format!("Nom non enregistré : {error}");
                    }
                    self.refresh();
                }
            }
            self.typing = Typing::None;
        }
    }

    fn save_keys(&mut self) {
        if let Err(error) = self.keys.save(self.config.as_deref(), "nes") {
            self.message = format!("Touches non enregistrées : {error}");
            return;
        }
        let codes = self.keys.nes_virtual_key_codes().map(|c| c.to_string()).join(",");
        self.broadcast(&format!("KEYS {codes}"));
        self.message = "Touches enregistrées.".into();
    }

    pub fn shutdown(&mut self) {
        self.broadcast("QUIT");
        let start = Instant::now();
        while !self.sessions.is_empty() && start.elapsed() < Duration::from_secs(2) {
            self.sessions.retain_mut(|s| !matches!(s.child.try_wait(), Ok(Some(_))));
            std::thread::sleep(Duration::from_millis(10));
        }
        for session in &mut self.sessions {
            let _ = session.child.kill();
            let _ = session.child.wait();
        }
        self.sessions.clear();
    }
}

fn record_module(version: Option<&str>) -> Result<(), String> {
    let path = default_user_state_path().map_err(|e| e.to_string())?;
    let store = ModuleStateStore::new(path);
    let mut state = store.load().map_err(|e| e.to_string())?;
    let id = ModuleId::new("nes").map_err(|e| e.to_string())?;
    match version {
        Some(version) => state.record_installed(id, version.to_owned()).map_err(|e| e.to_string())?,
        None => { state.record_uninstalled(&id); }
    }
    store.save(&state).map_err(|e| e.to_string())
}

/// Touches que l'hôte GhostEngine sait signaler.
fn pressed_key(input: &InputState) -> Option<egui::Key> {
    if input.enter_pressed { return Some(egui::Key::Enter); }
    if input.space_pressed { return Some(egui::Key::Space); }
    if input.backspace_pressed { return Some(egui::Key::Backspace); }
    if input.left_pressed { return Some(egui::Key::ArrowLeft); }
    if input.right_pressed { return Some(egui::Key::ArrowRight); }
    let typed = input.text_events.iter().find_map(|e| match e {
        TextInputEvent::Insert(t) => t.chars().next(),
        _ => None,
    });
    let c = typed.or_else(|| input.shortcut_keys.first().copied()).filter(char::is_ascii_alphanumeric)?;
    egui::Key::from_name(&c.to_ascii_uppercase().to_string())
}
