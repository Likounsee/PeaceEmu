#![forbid(unsafe_code)]
#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]
//! Interface PeaceEmu dessinée par GhostEngine, branchée sur les données réelles.

// Fichiers de l'application actuelle, réutilisés tels quels.
#[allow(dead_code)]
#[path = "../../../PeaceEmu/crates/desktop/src/game_covers.rs"]
mod game_covers;
#[allow(dead_code)]
#[path = "../../../PeaceEmu/crates/desktop/src/game_names.rs"]
mod game_names;
#[allow(dead_code)]
#[path = "../../../PeaceEmu/crates/desktop/src/key_bindings.rs"]
mod key_bindings;
#[allow(dead_code)]
#[path = "../../../PeaceEmu/crates/desktop/src/nes_module_manager.rs"]
mod nes_module_manager;
#[allow(dead_code)]
#[path = "../../../PeaceEmu/crates/desktop/src/preferences.rs"]
mod preferences;
#[allow(dead_code)]
#[path = "../../../PeaceEmu/crates/desktop/src/validation_history.rs"]
mod validation_history;

mod backend;
mod draw;
mod i18n;
mod pages;
mod pages_extra;
#[cfg(test)]
mod tests;
#[allow(dead_code)]
#[path = "../../../PeaceEmu/crates/desktop/src/update.rs"]
mod update;
mod updates;

use backend::{Action, Backend};
use draw::{Canvas, Weight, H, W};
use ghostengine::*;
use std::time::{Duration, Instant};

fn profile_log(message: &str) {
    if std::env::var_os("PEACEEMU_PROFILE_UI").is_none() {
        return;
    }
    let path = std::env::temp_dir().join("peaceemu-ui-profile.log");
    if let Ok(mut file) = std::fs::OpenOptions::new().create(true).append(true).open(path) {
        use std::io::Write;
        let _ = writeln!(file, "{message}");
    }
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    // mêmes options en ligne de commande que l'application actuelle
    match args.first().map(String::as_str) {
        Some("--version" | "-V") => {
            println!("PeaceEmu {}", env!("CARGO_PKG_VERSION"));
            return Ok(());
        }
        Some("--help" | "-h") => {
            println!("PeaceEmu {}\n\nUsage: PeaceEmu [OPTIONS]\n\nOptions:\n  -h, --help     Print this help message\n  -V, --version  Print version information\n  --config PATH  Use another preferences file", env!("CARGO_PKG_VERSION"));
            return Ok(());
        }
        Some("--config") if args.len() == 2 => {}
        Some(other) => return Err(format!("unknown argument: {other}; try --help").into()),
        None => {}
    }
    #[cfg(windows)]
    {
        let app_id = match option_env!("PEACEEMU_CHANNEL").unwrap_or("stable") {
            "dev" => "Likounsee.PeaceEmu.Dev",
            _ => "Likounsee.PeaceEmu.Stable",
        };
        if let Err(error) = windows_app_identity::set_current_process_app_user_model_id(app_id) {
            eprintln!("PeaceEmu: could not set Windows taskbar identity: {error}");
        }
    }
    // --config <fichier> : utiliser une autre configuration que celle de PeaceEmu.
    let config = match args.iter().position(|a| a == "--config") {
        Some(i) => Some(args.get(i + 1).ok_or("--config attend un chemin")?.into()),
        None => preferences::config_file_path(),
    };
    // Initialisation hors du thread UI : l'ouverture de la fenêtre ne doit pas
    // attendre la lecture des préférences, l'indexation de la bibliothèque et les polices.
    let (canvas_tx, canvas_rx) = std::sync::mpsc::channel();
    std::thread::Builder::new()
        .name("peaceemu-graphics-startup".into())
        .spawn(move || {
            let canvas = match Canvas::new() {
                Ok(canvas) => canvas,
                Err(error) => {
                    let _ = canvas_tx.send(Err(error.to_string()));
                    return;
                }
            };
            let _ = canvas_tx.send(Ok(canvas));
        })?;
    let mut canvas: Option<Canvas> = None;
    let mut app: Option<Backend> = None;
    let mut splash_rendered = false;
    let mut dirty = true;
    // GhostEngine expose actuellement le titre, les dimensions et le redimensionnement.
    // Le plein écran et l'icône attendent une extension de son API native.
    let window = HostWindowConfig::new("PeaceEmu", W, H);
    NativeWindowSurface::run_with_config_control(window, move |out, events, clipboard| {
        if canvas.is_none() {
            match canvas_rx.try_recv() {
                Ok(Ok(ready_canvas)) => canvas = Some(ready_canvas),
                Ok(Err(error)) => {
                    eprintln!("PeaceEmu graphics initialization failed: {error}");
                    return HostRunControl::Exit;
                }
                Err(std::sync::mpsc::TryRecvError::Empty) => {
                    out.clear(Color::rgb(15, 18, 23));
                    return HostRunControl::RedrawAfter(Duration::from_millis(16));
                }
                Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                    eprintln!("PeaceEmu graphics initialization worker stopped unexpectedly");
                    return HostRunControl::Exit;
                }
            }
        }
        if app.is_none() {
            let canvas = canvas
                .as_mut()
                .expect("graphics initialization was checked");
            let (ow, oh) = (out.width().max(1), out.height().max(1));
            let scale = (ow as f32 / W as f32).min(oh as f32 / H as f32);
            let (dw, dh) = (
                ((W as f32 * scale) as u32).max(1),
                ((H as f32 * scale) as u32).max(1),
            );
            let (dx, dy) = (ow.saturating_sub(dw) / 2, oh.saturating_sub(dh) / 2);
            if !splash_rendered {
                canvas.fb.clear(Color::rgb(15, 18, 23));
                let title = "Démarrage de PeaceEmu…";
                let width = canvas.width(title, 26.0, Weight::Medium);
                canvas.text(
                    ((W as f32 - width) / 2.0) as i32,
                    (H / 2) as i32,
                    title,
                    26.0,
                    Weight::Medium,
                    Color::rgb(230, 235, 242),
                    W,
                );
                if ow != W || oh != H {
                    if let Err(error) = canvas.sync_present_texture() {
                        eprintln!("Failed to prepare startup screen: {error}");
                    }
                }
                splash_rendered = true;
                let present_started = Instant::now();\n        canvas.present(out, Rect::new(dx, dy, dw, dh));\n        let present_elapsed = present_started.elapsed();\n        let callback_elapsed = callback_started.elapsed();\n        if callback_elapsed >= Duration::from_millis(8) || tick_elapsed >= Duration::from_millis(4) || render_elapsed >= Duration::from_millis(4) || present_elapsed >= Duration::from_millis(4) {\n            profile_log(&format!(\n                "callback_ms={:.2} tick_ms={:.2} render_ms={:.2} present_ms={:.2} page={:?} dirty={}",\n                callback_elapsed.as_secs_f64() * 1000.0,\n                tick_elapsed.as_secs_f64() * 1000.0,\n                render_elapsed.as_secs_f64() * 1000.0,\n                present_elapsed.as_secs_f64() * 1000.0,\n                app.page,\n                render_elapsed > Duration::ZERO,\n            ));\n        }
                return HostRunControl::RedrawAfter(Duration::from_millis(16));
            }

            // ApplicationController owns emulator cores that are not Send.
            // Keep the backend/runtime on the UI thread; only graphics setup is
            // moved to the startup worker.
            let mut ready_backend = Backend::new(config.clone());
            ready_backend.updates.start_check();
            app = Some(ready_backend);
            dirty = true;
        }
        let callback_started = Instant::now();\n        let app = app.as_mut().expect("backend initialization was checked");
        let canvas = canvas
            .as_mut()
            .expect("graphics initialization was checked");
        dirty |= canvas.poll_cover_reads();
        let mut inputs = Vec::new();
        let mut close = false;
        for event in events {
            match event {
                HostEvent::CloseRequested => close = true,
                HostEvent::Input(input) => inputs.push(input),
                HostEvent::Resized { .. }
                | HostEvent::ScaleFactorChanged { .. }
                | HostEvent::FocusChanged { .. } => dirty = true,
                // Une demande de présentation n'implique pas que le contenu UI
                // ait changé : éviter de reconstruire la page à chaque tick.
                HostEvent::RedrawRequested => {}
            }
        }
        if close {
            app.shutdown();
            return HostRunControl::Exit;
        }
        let (ow, oh) = (out.width().max(1), out.height().max(1));
        let k = (ow as f32 / W as f32).min(oh as f32 / H as f32);
        let (dw, dh) = (
            ((W as f32 * k) as u32).max(1),
            ((H as f32 * k) as u32).max(1),
        );
        let (dx, dy) = (ow.saturating_sub(dw) / 2, oh.saturating_sub(dh) / 2);
        for input in inputs {
            // Le host envoie aussi un InputState après un simple mouvement de
            // souris. Sans hover UI, cela ne change rien à l'écran : ne pas
            // reconstruire toute la page pour ce type d'événement.
            let keyboard_activity = !input.text_events.is_empty()
                || !input.shortcut_keys.is_empty()
                || !input.pressed_characters.is_empty()
                || input.backspace_pressed
                || input.delete_pressed
                || input.left_pressed
                || input.right_pressed
                || input.home_pressed
                || input.end_pressed
                || input.page_up_pressed
                || input.page_down_pressed
                || input.enter_pressed
                || input.space_pressed
                || input.tab_pressed
                || input.select_all_pressed
                || input.copy_pressed
                || input.cut_pressed
                || input.paste_pressed
                || input.escape_down
                || (app.capture.is_some()
                    && (input.control_down
                        || input.alt_down
                        || input.shift_down
                        || input.super_down));
            let clicked = input.left_mouse_pressed;
            let scrolled = input.scroll_delta_y != 0;
            dirty |= keyboard_activity || clicked || scrolled;
            app.keyboard(&input);
            if scrolled {
                app.apply(Action::Scroll(input.scroll_delta_y.signum()));
            }
            if clicked {
                if let Some(p) = input.mouse_position {
                    let x = ((p.x as f32 - dx as f32) / k) as i32;
                    let y = ((p.y as f32 - dy as f32) / k) as i32;
                    if let Some(action) = canvas.hit_at(x, y) {
                        app.apply(action);
                        // Rendering is batched through the dirty path below.
                    }
                }
            }
        }
        if let Some(text) = app.copy_request.take() {
            match clipboard.resolve(&ClipboardAction::Copy(text)) {
                Ok(_) => app.say(
                    "Diagnostic copié dans le presse-papiers.",
                    "Diagnostics copied to clipboard.",
                ),
                Err(error) => app.say(
                    format!("Copie impossible : {error}"),
                    format!("Could not copy: {error}"),
                ),
            }
            dirty = true;
        }
        let tick_started = Instant::now();\n        dirty |= app.tick();\n        let tick_elapsed = tick_started.elapsed();
        if app.quit_requested {
            app.shutdown();
            return HostRunControl::Exit;
        }
        if dirty {
            pages::render(&mut *canvas, &mut *app);
            // La plupart des fenêtres utilisent la résolution native du canvas :
            // ne pas créer de seconde copie de 5,76 Mo dans ce cas.
            if ow != W || oh != H {
                if let Err(error) = canvas.sync_present_texture() {
                    eprintln!("Failed to refresh UI presentation texture: {error}");
                }
            }
            dirty = false;
        }
        if ow != W || oh != H {
            out.clear(Color::BLACK);
        }
        canvas.present(out, Rect::new(dx, dy, dw, dh));
        if app.busy() || canvas.has_pending_covers() {
            // Le backend doit continuer à sonder les tâches et sessions, mais
            // 20 images/s suffisent à actualiser leur état sans saturer le CPU.
            HostRunControl::RedrawAfter(Duration::from_millis(50))
        } else {
            HostRunControl::Wait
        }
    })?;
    Ok(())
}
