//! État de l'application : tout passe par le code réel de PeaceEmu.

use crate::consoles;
use crate::key_bindings::{Key, KeyBindings};
use crate::{
    game_covers, game_names, gba_bios, gba_module_manager as gba, nes_module_manager as nes,
    preferences, validation_history,
};
use emulation_core::host_runtime::{HostRuntime, HostRuntimeConfig};
use emulation_core::module_management::ModuleId;
use emulation_core::module_state_store::{default_user_state_path, ModuleStateStore};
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
/// Mêmes couleurs prédéfinies que l'application actuelle (la première est la couleur par défaut).
/// Jeux par rangée dans la bibliothèque.
pub const LIBRARY_COLUMNS: usize = 4;

pub const ACCENTS: [[u8; 3]; 6] = [
    [79, 70, 229],
    [37, 99, 235],
    [13, 148, 136],
    [22, 163, 74],
    [234, 88, 12],
    [219, 39, 119],
];
/// Actions NES remappables (index dans `key_bindings::ACTIONS`).
pub const NES_ACTIONS: [usize; 8] = [0, 1, 2, 3, 4, 5, 8, 9];
/// Keyboard binding slots displayed in GBA hardware order.
pub const GBA_ACTIONS: [usize; 10] = [4, 5, 9, 8, 3, 2, 0, 1, 7, 6];

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Page {
    Home,
    Library,
    Systems,
    Settings,
}

#[derive(Clone, Copy, Debug)]
pub enum Action {
    Go(Page),
    Tab(usize),
    Filter(usize),
    Select(usize),
    Scroll(i32),
    Search,
    ClearSearch,
    Import,
    Remove,
    EditGame,
    SaveEdit,
    CancelEdit,
    Cover,
    Play,
    Session(usize, &'static str),
    Install,
    Uninstall,
    InstallGba,
    UninstallGba,
    ImportGbaBios,
    RemoveGbaBios,
    ControlProfile(usize),
    CancelUninstall,
    Brand(usize),
    Open(usize),
    ToggleInfo,
    CancelCapture,
    HexAccent,
    AccentSvPicker,
    AccentHuePicker,
    AdjustAccentComponent(u8, i16),
    CommitAccentPicker,
    TurboSet(u8),
    DismissWarning,
    InstallNow,
    Capture(usize),
    ResetKeys,
    Accent(usize),
    TurboMute,
    CopyDiagnostics,
    ResetName,
    RemoveCover,
    ToggleLanguageMenu,
    SetLanguage(usize),
    ResetAppearance,
    CheckUpdate,
    DownloadUpdate,
    InstallUpdate,
    DismissUpdate,
    CopyNotes,
}

/// Ligne affichée dans la bibliothèque.
pub enum LibraryRow {
    Header(String, usize),
    Cards(Vec<usize>),
}

#[derive(Clone, Copy, PartialEq)]
pub enum Typing {
    None,
    Search,
    Rename,
    Hex,
}

pub struct Game {
    pub path: PathBuf,
    pub title: String,
    /// Clés pré-normalisées : la recherche ne réalloue pas les chemins à chaque frappe.
    search_title: String,
    search_path: String,
    pub console: String,
    pub size: u64,
    pub available: bool,
    pub validation: String,
}

pub struct Session {
    pub path: PathBuf,
    pub paused: bool,
    pub running: bool,
    pub last_event: String,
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
    Step(u8, &'static str, String),
    Done(Result<String, String>),
}

pub(crate) fn requires_gba_bios(extension: &str) -> bool {
    extension.eq_ignore_ascii_case("gba") || extension.eq_ignore_ascii_case("agb")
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
    keys_gba: KeyBindings,
    /// 0 = NES, 1 = GBA in the controls settings page.
    pub controls_profile: usize,
    pub games: Vec<Game>,
    consoles: Vec<String>,
    pub sessions: Vec<Session>,
    job: Option<Job>,
    pub installed: Option<PathBuf>,
    pub installed_gba: Option<PathBuf>,
    /// BIOS fourni par le joueur, copié dans le dossier de données local.
    pub gba_bios: Option<PathBuf>,
    pub page: Page,
    pub tab: usize,
    pub filter: usize,
    pub selected: Option<PathBuf>,
    pub scroll: usize,
    pub search: String,
    pub typing: Typing,
    /// Fenêtre « Modifier le jeu » ouverte.
    pub editing: bool,
    pub edit: String,
    pub capture: Option<usize>,
    pub confirm_uninstall: bool,
    pub dark: bool,
    pub accent: [u8; 3],
    pub language: String,
    pub language_menu_open: bool,
    pub turbo_speed: f32,
    pub turbo_mute: bool,
    pub message: String,
    pub copy_request: Option<String>,
    pub updates: crate::updates::Updates,
    pub quit_requested: bool,
    pub progress: Option<(u8, &'static str, String)>,
    pub brand: usize,
    pub show_info: bool,
    pub import_warning: Option<String>,
    pub install_after_download: bool,
    last_click: Option<(usize, Instant)>,
    held_modifiers: [bool; 4],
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

impl Backend {
    pub fn new(config: Option<PathBuf>) -> Self {
        let _profile_scope =
            ghostengine::ProfileScope::new("backend::new", file!(), line!(), module_path!());
        let host = HostRuntime::new(HostRuntimeConfig::default())
            .expect("configuration d'hôte par défaut");
        let mut app = Self {
            controller: ApplicationController::new(host),
            validated: config
                .as_deref()
                .map(validation_history::load)
                .unwrap_or_default(),
            names: config.as_deref().map(game_names::load).unwrap_or_default(),
            covers: config.as_deref().map(game_covers::load).unwrap_or_default(),
            keys: KeyBindings::load(config.as_deref(), "nes"),
            keys_gba: KeyBindings::load_isolated(config.as_deref(), "gba"),
            controls_profile: 0,
            can_save: config.is_some(),
            config: config.clone(),
            missing: vec![],
            games: vec![],
            consoles: vec!["Toutes".to_owned()],
            sessions: vec![],
            job: None,
            installed: nes::installed_executable_path(),
            installed_gba: gba::installed_executable_path(),
            gba_bios: gba_bios::configured_path(config.as_deref()),
            page: Page::Home,
            tab: 0,
            filter: 0,
            selected: None,
            scroll: 0,
            search: String::new(),
            typing: Typing::None,
            editing: false,
            edit: String::new(),
            capture: None,
            confirm_uninstall: false,
            dark: true,
            accent: ACCENTS[0],
            language: preferences::system_language(),
            language_menu_open: false,
            turbo_speed: 4.0,
            turbo_mute: false,
            message: String::new(),
            copy_request: None,
            updates: Default::default(),
            quit_requested: false,
            progress: None,
            brand: 0,
            show_info: false,
            import_warning: None,
            install_after_download: false,
            last_click: None,
            held_modifiers: [false; 4],
        };
        let Some(path) = app.config.clone() else {
            app.message = "Aucun dossier de configuration : rien ne sera enregistré.".into();
            return app;
        };
        match preferences::load_preferences(&path) {
            Ok(Some(saved)) => {
                app.accent = saved.accent_rgb;
                // une langue sans pack de traduction retombe sur le français
                app.language = if crate::i18n::LANGUAGES
                    .iter()
                    .any(|(code, _)| *code == saved.language)
                {
                    saved.language
                } else {
                    "fr".to_owned()
                };
                app.turbo_speed = saved.turbo_speed.clamp(0.5, 4.0);
                app.turbo_mute = saved.turbo_mute_audio;
                for game in saved.paths {
                    if app
                        .controller
                        .import_content(&game, MAX_CONTENT_BYTES)
                        .is_err()
                    {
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
                app.message =
                    format!("Préférences illisibles ({error}). Elles ne seront pas modifiées.");
            }
        }
        app.refresh();
        app
    }

    fn refresh(&mut self) {
        let _profile_scope =
            ghostengine::ProfileScope::new("backend::refresh", file!(), line!(), module_path!());
        self.games = self
            .controller
            .library()
            .entries()
            .map(|entry| {
                let path = entry.path().to_path_buf();
                let console =
                    consoles::console_of(path.extension().and_then(|e| e.to_str()).unwrap_or(""))
                        .to_owned();
                let validation = match entry.validation() {
                    ContentValidation::Rejected(reason) => format!("Refusée : {reason}"),
                    ContentValidation::Accepted => "Acceptée au dernier lancement".into(),
                    ContentValidation::Pending if self.validated.contains(&path) => {
                        "Acceptée au dernier lancement".into()
                    }
                    ContentValidation::Pending => "En attente jusqu'au lancement".into(),
                };
                let title = self
                    .names
                    .get(&path)
                    .cloned()
                    .unwrap_or_else(|| entry.title().to_owned());
                let search_title = title.to_lowercase();
                let search_path = path.to_string_lossy().to_lowercase();
                Game {
                    path,
                    title,
                    search_title,
                    search_path,
                    console,
                    size: entry.size_bytes(),
                    available: entry.availability() == ContentAvailability::Available,
                    validation,
                }
            })
            .collect();
        self.games
            .sort_by_key(|g| (consoles::rank(&g.console), g.search_title.clone()));
        self.consoles.clear();
        self.consoles.push("Toutes".to_owned());
        for game in &self.games {
            if !self.consoles.iter().any(|console| console == &game.console) {
                self.consoles.push(game.console.clone());
            }
        }
        if !self
            .games
            .iter()
            .any(|g| Some(&g.path) == self.selected.as_ref())
        {
            self.selected = self.games.first().map(|g| g.path.clone());
        }
    }

    /// Message bilingue.
    pub fn say(&mut self, fr: impl Into<String>, en: impl Into<String>) {
        self.message = if self.english() { en.into() } else { fr.into() };
    }

    pub fn english(&self) -> bool {
        self.language == "en"
    }

    /// Index de la partie en cours pour ce jeu, s'il est ouvert.
    pub fn running_index(&self, path: &Path) -> Option<usize> {
        self.sessions
            .iter()
            .position(|s| s.running && s.path == path)
    }

    pub fn running(&self) -> usize {
        self.sessions.iter().filter(|s| s.running).count()
    }

    pub fn consoles(&self) -> &[String] {
        &self.consoles
    }

    /// Nombre de jeux d'une console dans la bibliothèque.
    pub fn console_count(&self, console: &str) -> usize {
        self.games.iter().filter(|g| g.console == console).count()
    }

    /// Lignes de la bibliothèque : un titre par console (vue « Toutes »),
    /// suivi des jeux par rangées de `per_row`.
    pub fn library_rows(&self, per_row: usize) -> Vec<LibraryRow> {
        let visible = self.visible();
        let grouped = self.filter == 0;
        let mut rows = Vec::new();
        let mut start = 0;
        while start < visible.len() {
            let console = &self.games[visible[start]].console;
            let end = if grouped {
                start
                    + visible[start..]
                        .iter()
                        .take_while(|&&i| &self.games[i].console == console)
                        .count()
            } else {
                visible.len()
            };
            if grouped {
                rows.push(LibraryRow::Header(console.clone(), end - start));
            }
            for chunk in visible[start..end].chunks(per_row) {
                rows.push(LibraryRow::Cards(chunk.to_vec()));
            }
            start = end;
        }
        rows
    }

    /// Index des jeux visibles, groupés par console.
    pub fn visible(&self) -> Vec<usize> {
        let wanted = self.consoles.get(self.filter).filter(|_| self.filter > 0);
        // Les clés minuscules sont calculées une seule fois dans refresh().
        let terms: Vec<String> = self
            .search
            .split_whitespace()
            .map(str::to_lowercase)
            .collect();
        self.games
            .iter()
            .enumerate()
            .filter_map(|(index, game)| {
                (wanted.is_none_or(|console| *console == game.console)
                    && terms.iter().all(|term| {
                        game.search_title.contains(term) || game.search_path.contains(term)
                    }))
                .then_some(index)
            })
            .collect()
    }

    pub fn current(&self) -> Option<&Game> {
        self.games
            .iter()
            .find(|g| Some(&g.path) == self.selected.as_ref())
    }

    pub fn entry(&self, path: &Path) -> Option<&host_app::library::ContentEntry> {
        self.controller.library().get(path)
    }

    pub fn has_custom_name(&self, path: &Path) -> bool {
        self.names.contains_key(path)
    }

    pub fn key_label(&self, action: usize) -> String {
        if self.controls_profile == 1 {
            self.keys_gba.display_label(action, !self.english())
        } else {
            self.keys.display_label(action, !self.english())
        }
    }

    /// Met à jour la couleur depuis le sélecteur HSV (coordonnées de la fenêtre UI 1600×900).
    pub fn update_accent_picker(&mut self, action: Action, x: i32, y: i32) -> bool {
        let old = self.accent;
        let (mut hue, mut saturation, mut value) = rgb_to_hsv(self.accent);
        match action {
            Action::AccentSvPicker => {
                const X: i32 = 92;
                const Y: i32 = 340;
                const W: i32 = 300;
                const H: i32 = 128;
                saturation = ((x - X) as f32 / (W - 1) as f32).clamp(0.0, 1.0);
                value = (1.0 - (y - Y) as f32 / (H - 1) as f32).clamp(0.0, 1.0);
            }
            Action::AccentHuePicker => {
                const X: i32 = 92;
                const W: i32 = 300;
                hue = ((x - X) as f32 / (W - 1) as f32).clamp(0.0, 1.0) * 360.0;
            }
            _ => return false,
        }
        self.accent = hsv_to_rgb(hue, saturation, value);
        if self.accent != old {
            self.edit = format!(
                "#{:02X}{:02X}{:02X}",
                self.accent[0], self.accent[1], self.accent[2]
            );
            true
        } else {
            false
        }
    }

    /// Enregistre une seule fois à la fin du glissement, pas à chaque pixel parcouru.
    pub fn commit_accent_picker(&mut self) {
        self.save();
    }

    fn adjust_accent_component(&mut self, component: u8, delta: i16) {
        let (mut hue, mut saturation, mut value) = rgb_to_hsv(self.accent);
        match component {
            0 => hue = (hue + f32::from(delta)).rem_euclid(360.0),
            1 => saturation = (saturation + f32::from(delta) / 100.0).clamp(0.0, 1.0),
            2 => value = (value + f32::from(delta) / 100.0).clamp(0.0, 1.0),
            3..=5 => {
                let index = usize::from(component - 3);
                self.accent[index] = (i16::from(self.accent[index]) + delta).clamp(0, 255) as u8;
            }
            _ => return,
        }
        if component <= 2 {
            self.accent = hsv_to_rgb(hue, saturation, value);
        }
        self.edit = format!(
            "#{:02X}{:02X}{:02X}",
            self.accent[0], self.accent[1], self.accent[2]
        );
        self.save();
    }

    fn save(&mut self) {
        let Some(path) = self.config.clone().filter(|_| self.can_save) else {
            self.message =
                "Préférences non enregistrées (configuration indisponible ou illisible).".into();
            return;
        };
        let mut paths: Vec<PathBuf> = self
            .controller
            .library()
            .entries()
            .map(|e| e.path().to_path_buf())
            .collect();
        paths.extend(self.missing.iter().cloned());
        let options = preferences::PreferenceWriteOptions {
            language: &self.language,
            turbo_speed: self.turbo_speed,
            turbo_mute_audio: self.turbo_mute,
        };
        if let Err(error) = preferences::write_preferences_with_language_turbo_and_audio(
            &path,
            true,
            1.0,
            self.accent,
            options,
            &paths,
        ) {
            self.message = format!("Impossible d'enregistrer : {error}");
        }
    }

    pub fn apply(&mut self, action: Action) {
        if !matches!(action, Action::Scroll(_)) {
            self.typing = Typing::None;
            self.capture = None;
        }
        match action {
            Action::Go(page) => {
                self.page = page;
                self.scroll = 0;
            }
            Action::Tab(tab) => self.tab = tab,
            Action::Filter(filter) => {
                self.filter = filter;
                self.page = Page::Library;
                self.scroll = 0;
            }
            Action::Select(index) => {
                // double clic : lancer, comme dans l'application actuelle
                let double = self
                    .last_click
                    .is_some_and(|(i, at)| i == index && at.elapsed() < Duration::from_millis(450));
                self.last_click = (!double).then(|| (index, Instant::now()));
                self.selected = self.games.get(index).map(|g| g.path.clone());
                if double && self.current().is_some_and(|g| g.available) {
                    self.play();
                }
            }
            Action::Open(index) => {
                self.selected = self.games.get(index).map(|g| g.path.clone());
                self.page = Page::Library;
                self.search.clear();
                self.filter = 0;
                self.scroll = self
                    .visible()
                    .iter()
                    .position(|&i| i == index)
                    .map_or(0, |p| (p / 4).saturating_sub(1));
            }
            Action::ToggleInfo => self.show_info = !self.show_info,
            Action::Brand(brand) => self.brand = brand,
            Action::DismissWarning => self.import_warning = None,
            Action::CancelUninstall => self.confirm_uninstall = false,
            Action::CancelCapture => self.capture = None,
            Action::HexAccent => {
                self.edit = format!(
                    "#{:02X}{:02X}{:02X}",
                    self.accent[0], self.accent[1], self.accent[2]
                );
                self.typing = Typing::Hex;
            }
            Action::AccentSvPicker | Action::AccentHuePicker => {}
            Action::AdjustAccentComponent(component, delta) => {
                self.adjust_accent_component(component, delta);
            }
            Action::CommitAccentPicker => self.commit_accent_picker(),
            Action::InstallNow => {
                if self.updates.staged.is_some() {
                    self.apply(Action::InstallUpdate);
                } else {
                    self.install_after_download = true;
                    self.updates.start_download();
                }
            }
            Action::Scroll(direction) => {
                if self.page == Page::Library {
                    let rows = self.library_rows(LIBRARY_COLUMNS).len();
                    self.scroll = if direction > 0 {
                        (self.scroll + 1).min(rows.saturating_sub(1))
                    } else {
                        self.scroll.saturating_sub(1)
                    };
                }
            }
            Action::Search => {
                self.typing = Typing::Search;
                self.page = Page::Library;
            }
            Action::ClearSearch => {
                self.search.clear();
                self.filter = 0;
                self.scroll = 0;
            }
            Action::Import => self.import(),
            Action::Remove => self.remove(),
            Action::EditGame => {
                if let Some(title) = self.current().map(|g| g.title.clone()) {
                    self.edit = title;
                    self.typing = Typing::Rename;
                    self.editing = true;
                }
            }
            Action::SaveEdit => self.finish_edit(true),
            Action::CancelEdit => self.finish_edit(false),
            Action::Cover => self.choose_cover(),
            Action::Play => self.play(),
            Action::Session(index, command) => {
                if let Some(session) = self.sessions.get_mut(index).filter(|s| s.running) {
                    let result = writeln!(session.commands, "{command}")
                        .and_then(|()| session.commands.flush());
                    match result {
                        Ok(()) if command == "QUIT" => session.quit_at = Some(Instant::now()),
                        Ok(()) => {}
                        Err(error) => {
                            self.message = format!("Commande non envoyée au module : {error}")
                        }
                    }
                }
            }
            Action::ResetName => {
                if let (Some(config), Some(path)) = (self.config.clone(), self.selected.clone()) {
                    let previous = self.names.remove(&path);
                    if let Err(error) = game_names::persist(&config, &self.names) {
                        if let Some(name) = previous {
                            self.names.insert(path, name);
                        }
                        self.message = format!("Nom non rétabli : {error}");
                    }
                    self.refresh();
                    if let Some(title) = self.current().map(|g| g.title.clone()) {
                        self.edit = title;
                    }
                }
            }
            Action::RemoveCover => {
                if let (Some(config), Some(path)) = (self.config.clone(), self.selected.clone()) {
                    let previous = self.covers.remove(&path);
                    if let Err(error) = game_covers::persist(&config, &self.covers) {
                        if let Some(cover) = previous {
                            self.covers.insert(path, cover);
                        }
                        self.message = format!("Jaquette non retirée : {error}");
                    }
                }
            }
            Action::ToggleLanguageMenu => {
                self.language_menu_open = !self.language_menu_open;
            }
            Action::SetLanguage(index) => {
                if let Some((language, _)) = crate::i18n::LANGUAGES.get(index) {
                    if self.language != *language {
                        self.language = (*language).to_owned();
                        self.message.clear();
                        self.save();
                    }
                }
                self.language_menu_open = false;
            }
            Action::ResetAppearance => {
                self.accent = ACCENTS[0];
                self.dark = true;
                self.save();
            }
            Action::CheckUpdate => self.updates.start_check(),
            Action::DownloadUpdate => self.updates.start_download(),
            Action::InstallUpdate => {
                if self.sessions.iter().any(|s| s.running) {
                    self.message = if self.english() {
                        "Close running games first.".into()
                    } else {
                        "Ferme d'abord les jeux en cours.".into()
                    };
                } else if self.updates.install() {
                    self.quit_requested = true;
                }
            }
            Action::DismissUpdate => {
                self.updates.prompt = false;
                self.install_after_download = false;
            }
            Action::CopyNotes => {
                if let Some(url) = self
                    .updates
                    .manifest
                    .as_ref()
                    .map(|m| m.release_notes_url.clone())
                {
                    if let Err(error) = open_url(&url) {
                        self.say(
                            format!("Lien copié (ouverture impossible : {error})"),
                            format!("Link copied (could not open: {error})"),
                        );
                        self.copy_request = Some(url);
                    }
                }
            }
            Action::Install => self.install(),
            Action::Uninstall => self.uninstall(),
            Action::InstallGba => self.install_gba(),
            Action::UninstallGba => self.uninstall_gba(),
            Action::ImportGbaBios => self.import_gba_bios(),
            Action::RemoveGbaBios => self.remove_gba_bios(),
            Action::ControlProfile(profile) => {
                self.controls_profile = profile.min(1);
                self.capture = None;
            }
            Action::Capture(index) => self.capture = Some(index),
            Action::ResetKeys => {
                if self.controls_profile == 1 {
                    self.keys_gba.reset();
                } else {
                    self.keys.reset();
                }
                self.save_keys();
            }
            Action::Accent(i) => {
                self.accent = ACCENTS[i];
                self.save();
            }
            Action::TurboSet(tenths) => {
                self.turbo_speed = f32::from(tenths.clamp(5, 40)) / 10.0;
                self.broadcast(&format!("TURBO_SPEED {:.1}", self.turbo_speed));
                let speed = self.turbo_speed;
                self.say(
                    format!("Vitesse turbo réglée sur {speed:.1}×."),
                    format!("Turbo speed set to {speed:.1}×."),
                );
                self.save();
            }
            Action::TurboMute => {
                self.turbo_mute = !self.turbo_mute;
                self.broadcast(&format!("TURBO_MUTE_AUDIO {}", u8::from(self.turbo_mute)));
                self.save();
            }
            Action::CopyDiagnostics => {
                let report = self
                    .diagnostics()
                    .iter()
                    .map(|(label, value)| format!("{label} : {value}"))
                    .collect::<Vec<_>>()
                    .join("\n");
                self.copy_request = Some(format!("PeaceEmu\n{report}"));
            }
        }
    }

    /// Lignes de diagnostic affichées et copiées.
    pub fn diagnostics(&self) -> Vec<(String, String)> {
        let en = self.english();
        let none = if en { "none" } else { "aucun" };
        let row = |fr: &str, english: &str, value: String| {
            (if en { english } else { fr }.to_owned(), value)
        };
        vec![
            row("Version", "Version", env!("CARGO_PKG_VERSION").into()),
            row(
                "Plateforme",
                "Platform",
                format!("{} / {}", std::env::consts::OS, std::env::consts::ARCH),
            ),
            row(
                "Éléments de la bibliothèque",
                "Library items",
                self.games.len().to_string(),
            ),
            row(
                "Parties en cours",
                "Running games",
                self.running().to_string(),
            ),
            row(
                "Module NES",
                "NES module",
                self.installed
                    .as_ref()
                    .map_or(none.into(), |p| p.display().to_string()),
            ),
            row(
                "Configuration",
                "Configuration",
                self.config
                    .as_ref()
                    .map_or(none.into(), |p| p.display().to_string()),
            ),
            row(
                "État des mises à jour",
                "Update status",
                if en {
                    self.updates.status.1.clone()
                } else {
                    self.updates.status.0.clone()
                },
            ),
            row(
                "Mise à jour préparée",
                "Staged update",
                self.updates
                    .staged
                    .as_ref()
                    .map_or(none.into(), |p| p.display().to_string()),
            ),
            row(
                "Dernier message",
                "Latest message",
                crate::i18n::message(en, &self.message),
            ),
        ]
    }

    fn import(&mut self) {
        let Some(files) = rfd::FileDialog::new()
            .set_title(if self.english() {
                "Import games"
            } else {
                "Importer des jeux"
            })
            .add_filter(
                if self.english() {
                    "Supported games"
                } else {
                    "Jeux compatibles"
                },
                &consoles::import_extensions(),
            )
            .add_filter(
                if self.english() {
                    "All files"
                } else {
                    "Tous les fichiers"
                },
                &["*"],
            )
            .pick_files()
        else {
            return;
        };
        self.import_files(files);
    }

    pub fn import_files(&mut self, files: Vec<PathBuf>) {
        let (mut added, mut rejected, mut failures) = (0usize, 0usize, Vec::new());
        let mut first = None;
        for file in files {
            let result = validate_import_file(&file, self.english()).and_then(|()| {
                self.controller
                    .import_content(&file, MAX_CONTENT_BYTES)
                    .map(|entry| entry.path().to_path_buf())
                    .map_err(|e| e.to_string())
            });
            match result {
                Ok(path) => {
                    self.missing.retain(|m| *m != path);
                    first.get_or_insert(path);
                    added += 1;
                }
                Err(error) => {
                    rejected += 1;
                    if failures.len() < 3 {
                        failures.push(format!("{} : {error}", file.display()));
                    }
                }
            }
        }
        if let Some(path) = first {
            self.selected = Some(path);
        }
        self.refresh();
        let en = self.english();
        let mut summary = if rejected == 0 {
            if en {
                format!("Imported {added} ROM(s) into your library.")
            } else {
                format!("{added} ROM(s) importée(s) dans la bibliothèque.")
            }
        } else if en {
            format!(
                "Imported {added} ROM(s); {rejected} file(s) skipped or rejected.\n{}",
                failures.join("\n")
            )
        } else {
            format!(
                "{added} ROM(s) importée(s) ; {rejected} fichier(s) ignoré(s) ou refusé(s).\n{}",
                failures.join("\n")
            )
        };
        if rejected > failures.len() {
            let more = rejected - failures.len();
            summary.push_str(&if en {
                format!("\nand {more} more error(s)")
            } else {
                format!("\net {more} autre(s) erreur(s)")
            });
        }
        self.message = summary.lines().next().unwrap_or_default().to_owned();
        self.import_warning = (rejected > 0).then_some(summary);
        if added > 0 {
            self.page = Page::Library;
            self.save();
        }
    }

    fn remove(&mut self) {
        let Some(path) = self.selected.clone() else {
            return;
        };
        match self.controller.forget_content(&path) {
            Ok(_) => {
                self.message = "Jeu retiré de la bibliothèque (le fichier est conservé).".into();
                self.refresh();
                self.save();
            }
            Err(error) => self.message = error.to_string(),
        }
    }

    fn import_gba_bios(&mut self) {
        let Some(config) = self.config.clone().filter(|_| self.can_save) else {
            self.say(
                "Configuration indisponible : impossible d'enregistrer le BIOS.",
                "Configuration unavailable: cannot store the BIOS.",
            );
            return;
        };
        let Some(source) = rfd::FileDialog::new()
            .set_title(if self.english() {
                "Import Game Boy Advance BIOS"
            } else {
                "Importer le BIOS Game Boy Advance"
            })
            .add_filter("GBA BIOS (16 KiB)", &["bin", "gba", "rom"])
            .add_filter(
                if self.english() {
                    "All files"
                } else {
                    "Tous les fichiers"
                },
                &["*"],
            )
            .pick_file()
        else {
            return;
        };
        match gba_bios::import(&source, &config) {
            Ok(path) => {
                self.gba_bios = Some(path);
                self.say(
                    "BIOS GBA importé et enregistré localement.",
                    "GBA BIOS imported and stored locally.",
                );
            }
            Err(error) => self.message = error,
        }
    }

    fn remove_gba_bios(&mut self) {
        let Some(config) = self.config.clone() else {
            return;
        };
        match gba_bios::remove(&config) {
            Ok(()) => {
                self.gba_bios = None;
                self.say("BIOS GBA retiré. Les jeux GBA en ont besoin ; les jeux GB/GBC restent lançables.", "GBA BIOS removed. GBA games require it; GB/GBC games can still launch.");
            }
            Err(error) => self.message = error,
        }
    }

    fn choose_cover(&mut self) {
        let (Some(config), Some(game)) = (self.config.clone(), self.selected.clone()) else {
            return;
        };
        let Some(image) = rfd::FileDialog::new()
            .add_filter("Images", &["png", "jpg", "jpeg", "webp"])
            .pick_file()
        else {
            return;
        };
        let result = game_covers::import_local(&config, &image).and_then(|stored| {
            self.covers.insert(game, stored);
            game_covers::persist(&config, &self.covers).map_err(|e| e.to_string())
        });
        self.message = match result {
            Ok(()) => "Jaquette enregistrée.".into(),
            Err(e) => e,
        };
    }

    fn play(&mut self) {
        let Some(path) = self.selected.clone() else {
            self.message = "Sélectionne d'abord un jeu.".into();
            return;
        };
        let extension = path.extension().and_then(|e| e.to_str()).unwrap_or("");
        let module_id = consoles::module_for(extension);
        let (executable, codes, module_name) = match module_id {
            Some("nes") => (
                self.installed.clone(),
                self.keys
                    .nes_virtual_key_codes()
                    .map(|code| code.to_string())
                    .join(","),
                "NES",
            ),
            Some("gba") => (
                self.installed_gba.clone(),
                self.keys_gba
                    .gba_virtual_key_codes()
                    .map(|code| code.to_string())
                    .join(","),
                "Game Boy / Game Boy Color / Game Boy Advance",
            ),
            _ => {
                self.message = "Aucun module disponible pour cette console.".into();
                return;
            }
        };
        if !path.is_file() {
            self.message = "Fichier introuvable.".into();
            return;
        }
        self.sessions.retain(|s| s.running || s.path != path);
        if self.sessions.iter().any(|s| s.path == path) {
            self.message = "Ce jeu est déjà ouvert.".into();
            return;
        }
        let Some(executable) = executable else {
            self.page = Page::Systems;
            self.message = format!("Installe d'abord le module {module_name}.");
            return;
        };
        if module_id == Some("gba")
            && !requires_gba_bios(extension)
            && !gba_module_manager::executable_supports_gb(&executable)
        {
            self.page = Page::Systems;
            self.message = "Mets à jour le module Game Boy Family vers la version 0.1.2 ou supérieure pour lancer les jeux GB/GBC.".into();
            return;
        }
        let mut command = Command::new(executable);
        command.arg(&path).arg("--keys").arg(codes);
        if module_id == Some("gba") && requires_gba_bios(extension) {
            let Some(bios) = self.gba_bios.as_ref().filter(|bios| {
                std::fs::metadata(bios).is_ok_and(|metadata| {
                    metadata.is_file() && metadata.len() == gba_bios::BIOS_SIZE
                })
            }) else {
                self.page = Page::Systems;
                self.message = "Importe un BIOS GBA valide pour lancer les jeux GBA (.gba/.agb). Les jeux GB/GBC n'en ont pas besoin.".into();
                return;
            };
            command.arg("--bios").arg(bios);
        }
        if let Ok(host) = std::env::current_exe() {
            command.arg("--host-executable").arg(host);
        }
        let spawned = command
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn();
        match spawned {
            Ok(mut child) => {
                let (Some(commands), Some(output)) = (child.stdin.take(), child.stdout.take())
                else {
                    let _ = child.kill();
                    let _ = child.wait();
                    self.message = "Canal de communication avec le module indisponible.".into();
                    return;
                };
                let (sender, events) = mpsc::channel();
                std::thread::spawn(move || {
                    for line in BufReader::new(output).lines() {
                        let Ok(line) = line else { break };
                        if line.len() <= 2048 && sender.send(line).is_err() {
                            break;
                        }
                    }
                });
                self.sessions.push(Session {
                    path: path.clone(),
                    paused: false,
                    running: true,
                    last_event: String::new(),
                    child,
                    commands,
                    events,
                    quit_at: None,
                });
                let index = self.sessions.len() - 1;
                self.apply(Action::Session(
                    index,
                    if self.turbo_mute {
                        "TURBO_MUTE_AUDIO 1"
                    } else {
                        "TURBO_MUTE_AUDIO 0"
                    },
                ));
                let speed = format!("TURBO_SPEED {:.1}", self.turbo_speed);
                self.broadcast(&speed);
                self.controller
                    .library_mut()
                    .record_validation(&path, ContentValidation::Accepted);
                self.validated.insert(path);
                if let Err(error) =
                    validation_history::save(self.config.as_deref(), &self.validated)
                {
                    self.message = format!("Historique non enregistré : {error}");
                } else {
                    self.message = format!("Module {module_name} démarré.");
                }
                self.refresh();
            }
            Err(error) => {
                self.controller
                    .library_mut()
                    .record_validation(&path, ContentValidation::Rejected(error.to_string()));
                self.validated.remove(&path);
                let _ = validation_history::save(self.config.as_deref(), &self.validated);
                self.message = format!("Impossible de démarrer le module {module_name} : {error}");
                self.refresh();
            }
        }
    }

    fn broadcast(&mut self, command: &str) {
        for session in self.sessions.iter_mut().filter(|s| s.running) {
            if let Err(error) =
                writeln!(session.commands, "{command}").and_then(|()| session.commands.flush())
            {
                self.message = format!("Réglage non transmis au module : {error}");
            }
        }
    }

    fn install(&mut self) {
        if self.job.is_some() {
            return;
        }
        let (sender, receiver) = mpsc::channel();
        std::thread::spawn(move || {
            let progress = sender.clone();
            let result = nes::install_latest(move |p| {
                let _ = progress.send(Progress::Step(p.percent, p.stage, p.detail));
            });
            let result = result.and_then(|path| {
                let version = path
                    .parent()
                    .and_then(|p| p.file_name())
                    .and_then(|n| n.to_str())
                    .and_then(|n| n.strip_prefix("nes-module-"));
                record_module("nes", version)?;
                Ok("Module NES installé.".to_owned())
            });
            let _ = sender.send(Progress::Done(result));
        });
        self.job = Some(Job::Install(receiver));
        self.progress = Some((0, "prepare", String::new()));
        self.message = "Installation du module NES…".into();
    }

    fn install_gba(&mut self) {
        if self.job.is_some() {
            return;
        }
        let (sender, receiver) = mpsc::channel();
        std::thread::spawn(move || {
            let progress = sender.clone();
            let result = gba::install_latest(move |p| {
                let _ = progress.send(Progress::Step(p.percent, p.stage, p.detail));
            });
            let result = result.and_then(|path| {
                let version = path
                    .parent()
                    .and_then(|parent| parent.file_name())
                    .and_then(|name| name.to_str())
                    .and_then(|name| name.strip_prefix("gba-module-"));
                record_module("gba", version)?;
                Ok("Module Game Boy Advance installé.".to_owned())
            });
            let _ = sender.send(Progress::Done(result));
        });
        self.job = Some(Job::Install(receiver));
        self.progress = Some((0, "prepare", String::new()));
        self.message = "Installation du module Game Boy Advance…".into();
    }

    fn uninstall_gba(&mut self) {
        if self.job.is_some() {
            return;
        }
        if self.sessions.iter().any(|session| session.running) {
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
            let result = gba::uninstall_all().and_then(|_| {
                record_module("gba", None)?;
                Ok("Module Game Boy Advance désinstallé.".to_owned())
            });
            let _ = sender.send(Progress::Done(result));
        });
        self.job = Some(Job::Uninstall(receiver));
    }

    fn uninstall(&mut self) {
        if self.job.is_some() {
            return;
        }
        if self.sessions.iter().any(|s| s.running) {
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
                record_module("nes", None)?;
                Ok("Module NES désinstallé.".to_owned())
            });
            let _ = sender.send(Progress::Done(result));
        });
        self.job = Some(Job::Uninstall(receiver));
    }

    pub fn job_label(&self) -> Option<&'static str> {
        self.job.as_ref().map(|job| match job {
            Job::Install(_) => "Installation…",
            Job::Uninstall(_) => "Désinstallation…",
        })
    }

    pub fn busy(&self) -> bool {
        self.job.is_some() || self.updates.busy() || self.sessions.iter().any(|s| s.running)
    }

    /// Lit les messages des modules et des tâches ; vrai s'il faut redessiner.
    pub fn tick(&mut self) -> bool {
        let _profile_scope =
            ghostengine::ProfileScope::new("backend::tick", file!(), line!(), module_path!());
        let mut changed = false;
        for session in &mut self.sessions {
            while let Ok(event) = session.events.try_recv() {
                changed = true;
                session.last_event = event.clone();
                match event.as_str() {
                    "EVENT|STATE|PAUSED" => session.paused = true,
                    "EVENT|STATE|RUNNING" => session.paused = false,
                    other => {
                        let console = consoles::console_of(
                            session
                                .path
                                .extension()
                                .and_then(|e| e.to_str())
                                .unwrap_or(""),
                        );
                        self.message = format!(
                            "Module {console} · {} : {}",
                            session
                                .path
                                .file_name()
                                .unwrap_or_default()
                                .to_string_lossy(),
                            other.trim_start_matches("EVENT|").replace('|', ": ")
                        )
                    }
                }
            }
            if session
                .quit_at
                .is_some_and(|t| t.elapsed() > Duration::from_secs(3))
            {
                let _ = session.child.kill();
            }
        }
        // une partie terminée disparaît : relancer le jeu reprend sa sauvegarde, ou repart de zéro
        for session in self.sessions.iter_mut().filter(|s| s.running) {
            if let Ok(Some(status)) = session.child.try_wait() {
                session.running = false;
                session.paused = false;
                if !status.success() && session.quit_at.is_none() {
                    let console = consoles::console_of(
                        session
                            .path
                            .extension()
                            .and_then(|e| e.to_str())
                            .unwrap_or(""),
                    );
                    self.message = format!("Le module {console} s'est arrêté : {status}");
                }
                changed = true;
            }
        }
        self.sessions.retain(|s| s.running);
        changed |= self.updates.tick();
        if self.install_after_download && !self.updates.busy() {
            self.install_after_download = false;
            if self.updates.staged.is_some() {
                self.apply(Action::InstallUpdate);
                changed = true;
            }
        }
        let mut finished = false;
        if let Some(Job::Install(receiver) | Job::Uninstall(receiver)) = &self.job {
            loop {
                match receiver.try_recv() {
                    Ok(Progress::Step(percent, stage, detail)) => {
                        self.progress = Some((percent, stage, detail));
                        changed = true;
                    }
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
            self.progress = None;
            self.installed = nes::installed_executable_path();
            self.installed_gba = gba::installed_executable_path();
            changed = true;
        }
        changed
    }

    pub fn keyboard(&mut self, input: &InputState) {
        let modifiers = [
            input.control_down,
            input.alt_down,
            input.shift_down,
            input.super_down,
        ];
        let new_modifier = (0..4).find(|&i| modifiers[i] && !self.held_modifiers[i]);
        self.held_modifiers = modifiers;
        if let Some(action) = self.capture {
            if input.escape_down {
                self.capture = None;
                return;
            }
            // les emplacements F25 à F28 représentent Ctrl, Alt, Maj et Windows dans PeaceEmu
            let key = pressed_key(input)
                .or_else(|| new_modifier.map(|i| [Key::F25, Key::F26, Key::F27, Key::F28][i]));
            if let Some(key) = key {
                self.capture = None;
                let assignment = if self.controls_profile == 1 {
                    self.keys_gba.assign_or_swap(action, key)
                } else {
                    self.keys.assign_or_swap(action, key)
                };
                match assignment {
                    Ok(swapped) => {
                        self.save_keys();
                        if let Some(other) = swapped {
                            let (fr, en) = crate::key_bindings::ACTIONS[other];
                            self.say(
                                format!("Touches échangées avec « {fr} »."),
                                format!("Keys swapped with {en}."),
                            );
                        }
                    }
                    Err(_) => self.say(
                        "Cette touche n'est pas prise en charge.",
                        "That key is not supported.",
                    ),
                }
            }
            return;
        }
        if self.typing == Typing::None {
            if input.escape_down {
                self.import_warning = None;
                self.confirm_uninstall = false;
                self.editing = false;
            }
            return;
        }
        if self.typing == Typing::Hex {
            for event in &input.text_events {
                if let TextInputEvent::Insert(text) | TextInputEvent::CompositionCommit(text) =
                    event
                {
                    for c in text.chars().filter(|c| c.is_ascii_hexdigit() || *c == '#') {
                        if self.edit.len() < 7 {
                            self.edit.push(c);
                        }
                    }
                }
            }
            if input.backspace_pressed {
                self.edit.pop();
            }
            if input.escape_down {
                self.typing = Typing::None;
            }
            if input.enter_pressed {
                match parse_hex(&self.edit) {
                    Some(color) => {
                        self.accent = color;
                        self.save();
                    }
                    None => self.say(
                        "Couleur invalide : utilise le format #RRVVBB.",
                        "Invalid color: use #RRGGBB.",
                    ),
                }
                self.typing = Typing::None;
            }
            return;
        }
        let renaming = self.typing == Typing::Rename;
        let field = if renaming {
            &mut self.edit
        } else {
            &mut self.search
        };
        for event in &input.text_events {
            if let TextInputEvent::Insert(text) | TextInputEvent::CompositionCommit(text) = event {
                for c in text.chars().filter(|c| !c.is_control()) {
                    if field.chars().count() < 120 {
                        field.push(c);
                    }
                }
            }
        }
        if input.backspace_pressed {
            field.pop();
        }
        if !renaming {
            self.scroll = 0;
        }
        if input.escape_down {
            if renaming {
                self.finish_edit(false);
            } else {
                self.typing = Typing::None;
            }
        }
        if input.enter_pressed {
            if renaming {
                self.finish_edit(true);
            } else {
                self.typing = Typing::None;
            }
        }
    }

    /// Ferme la fenêtre « Modifier le jeu », en enregistrant le nom si `save`.
    fn finish_edit(&mut self, save: bool) {
        if save {
            if let (Some(config), Some(path)) = (self.config.clone(), self.selected.clone()) {
                let name = self.edit.trim().to_owned();
                if name.is_empty() {
                    self.names.remove(&path);
                } else {
                    self.names.insert(path, name);
                }
                if let Err(error) = game_names::persist(&config, &self.names) {
                    self.message = format!("Nom non enregistré : {error}");
                }
                self.refresh();
            }
        }
        self.editing = false;
        self.typing = Typing::None;
    }

    fn save_keys(&mut self) {
        let (module_id, codes) = if self.controls_profile == 1 {
            (
                "gba",
                self.keys_gba
                    .gba_virtual_key_codes()
                    .map(|code| code.to_string())
                    .join(","),
            )
        } else {
            (
                "nes",
                self.keys
                    .nes_virtual_key_codes()
                    .map(|code| code.to_string())
                    .join(","),
            )
        };
        let result = if module_id == "gba" {
            self.keys_gba.save(self.config.as_deref(), module_id)
        } else {
            self.keys.save(self.config.as_deref(), module_id)
        };
        if let Err(error) = result {
            self.message = format!("Touches non enregistrées : {error}");
            return;
        }
        self.broadcast_module(module_id, &format!("KEYS {codes}"));
        self.message = "Touches enregistrées.".into();
    }

    fn broadcast_module(&mut self, module_id: &str, command: &str) {
        for session in self.sessions.iter_mut().filter(|session| {
            session.running
                && consoles::module_for(
                    session
                        .path
                        .extension()
                        .and_then(|extension| extension.to_str())
                        .unwrap_or(""),
                ) == Some(module_id)
        }) {
            if let Err(error) =
                writeln!(session.commands, "{command}").and_then(|()| session.commands.flush())
            {
                self.message = format!("Réglage non transmis au module : {error}");
            }
        }
    }

    pub fn shutdown(&mut self) {
        self.broadcast("QUIT");
        let start = Instant::now();
        while self
            .sessions
            .iter_mut()
            .any(|s| matches!(s.child.try_wait(), Ok(None)))
            && start.elapsed() < Duration::from_secs(2)
        {
            std::thread::sleep(Duration::from_millis(10));
        }
        for session in &mut self.sessions {
            let _ = session.child.kill();
            let _ = session.child.wait();
        }
        self.sessions.clear();
    }
}

fn record_module(module_id: &str, version: Option<&str>) -> Result<(), String> {
    let path = default_user_state_path().map_err(|e| e.to_string())?;
    let store = ModuleStateStore::new(path);
    let mut state = store.load().map_err(|e| e.to_string())?;
    let id = ModuleId::new(module_id).map_err(|e| e.to_string())?;
    match version {
        Some(version) => state
            .record_installed(id, version.to_owned())
            .map_err(|e| e.to_string())?,
        None => {
            state.record_uninstalled(&id);
        }
    }
    store.save(&state).map_err(|e| e.to_string())
}

/// Touche enfoncée pendant cette image.
pub fn pressed_key(input: &InputState) -> Option<Key> {
    let named = [
        (input.left_pressed, Key::ArrowLeft),
        (input.right_pressed, Key::ArrowRight),
        (input.enter_pressed, Key::Enter),
        (input.space_pressed, Key::Space),
        (input.backspace_pressed, Key::Backspace),
        (input.delete_pressed, Key::Delete),
        (input.home_pressed, Key::Home),
        (input.end_pressed, Key::End),
        (input.page_up_pressed, Key::PageUp),
        (input.page_down_pressed, Key::PageDown),
        (input.tab_pressed, Key::Tab),
    ];
    if let Some((_, key)) = named.into_iter().find(|(pressed, _)| *pressed) {
        return Some(key);
    }
    let typed = input.text_events.iter().find_map(|event| match event {
        TextInputEvent::Insert(text) => text.chars().next(),
        _ => None,
    });
    let character = typed.or_else(|| input.shortcut_keys.first().copied())?;
    Key::from_name(&character.to_ascii_uppercase().to_string()).or(match character {
        ',' => Some(Key::Comma),
        '.' => Some(Key::Period),
        '-' => Some(Key::Minus),
        '=' => Some(Key::Equals),
        '+' => Some(Key::Plus),
        ';' => Some(Key::Semicolon),
        ':' => Some(Key::Colon),
        '/' => Some(Key::Slash),
        '?' => Some(Key::Questionmark),
        '\\' => Some(Key::Backslash),
        '|' => Some(Key::Pipe),
        '[' => Some(Key::OpenBracket),
        ']' => Some(Key::CloseBracket),
        '`' => Some(Key::Backtick),
        _ => None,
    })
}

fn parse_hex(text: &str) -> Option<[u8; 3]> {
    let digits = text.trim_start_matches('#');
    if digits.len() != 6 {
        return None;
    }
    let value = u32::from_str_radix(digits, 16).ok()?;
    Some([(value >> 16) as u8, (value >> 8) as u8, value as u8])
}

/// Mêmes règles d'import que l'application actuelle.
fn validate_import_file(path: &Path, english: bool) -> Result<(), String> {
    let pick = |fr: &str, en: &str| {
        if english {
            en.to_owned()
        } else {
            fr.to_owned()
        }
    };
    let extension = path
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or_default();
    if !["gb", "gbc", "gba", "agb", "nes"]
        .iter()
        .any(|s| extension.eq_ignore_ascii_case(s))
    {
        return Err(pick(
            "format non pris en charge : choisis une ROM .gb, .gbc, .gba, .agb ou .nes",
            "unsupported file type: choose a .gb, .gbc, .gba, .agb or .nes ROM",
        ));
    }
    let metadata = std::fs::metadata(path).map_err(|e| e.to_string())?;
    if !metadata.is_file() {
        return Err(pick(
            "ce n'est pas un fichier",
            "the selected path is not a file",
        ));
    }
    if metadata.len() == 0 {
        return Err(pick("le fichier est vide", "the file is empty"));
    }
    if metadata.len() > MAX_CONTENT_BYTES {
        return Err(pick(
            "le fichier dépasse la limite de 32 Mio",
            "file exceeds the 32 MiB import limit",
        ));
    }
    Ok(())
}

fn open_url(url: &str) -> Result<(), String> {
    if !url.starts_with("https://") {
        return Err("lien non https".into());
    }
    let program = if cfg!(windows) {
        "explorer"
    } else if cfg!(target_os = "macos") {
        "open"
    } else {
        "xdg-open"
    };
    Command::new(program)
        .arg(url)
        .spawn()
        .map(drop)
        .map_err(|e| e.to_string())
}

#[cfg(all(test, unix))]
impl Backend {
    /// Ajoute une session reliée à `cat`, qui renvoie sur sa sortie les commandes reçues.
    pub fn attach_fake_session(&mut self, path: PathBuf) {
        let mut child = std::process::Command::new("cat")
            .stdin(std::process::Stdio::piped())
            .stdout(std::process::Stdio::piped())
            .spawn()
            .unwrap();
        let commands = child.stdin.take().unwrap();
        let (sender, events) = std::sync::mpsc::channel();
        let output = child.stdout.take().unwrap();
        std::thread::spawn(move || {
            use std::io::BufRead;
            for line in std::io::BufReader::new(output)
                .lines()
                .map_while(Result::ok)
            {
                let _ = sender.send(line);
            }
        });
        self.sessions.push(Session {
            path,
            paused: false,
            running: true,
            last_event: String::new(),
            child,
            commands,
            events,
            quit_at: None,
        });
    }
}

#[cfg(all(test, unix))]
impl Backend {
    pub fn shutdown_one_for_test(&mut self, index: usize) {
        let _ = self.sessions[index].child.kill();
        let _ = self.sessions[index].child.wait();
    }
}
