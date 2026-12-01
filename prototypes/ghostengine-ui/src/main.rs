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
use std::time::Duration;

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
    // Charger le framebuffer et les polices hors du thread UI pour afficher rapidement
    // la fenêtre. Le Backend reste sur le thread UI car les cœurs ne sont pas Send.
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
    let profiling = std::env::var_os("PEACEEMU_PROFILE_UI").is_some();
    if profiling {
        ghostengine::Profiler::start();
    }
    let mut canvas: Option<Canvas> = None;
    let mut app: Option<Backend> = None;
    let mut splash_rendered = false;
    let mut dirty = true;
    let mut accent_drag: Option<Action> = None;
    // Démarrer en plein écran sans perdre le redimensionnement ni le retour
    // en mode fenêtré (F11 ou Alt+Entrée). Le host transmet chaque changement
    // de dimensions ; l'interface est alors recalculée dans le viewport courant.
    let mut window = HostWindowConfig::new("PeaceEmu", W, H);
    window.fullscreen = true;
    window.fullscreen_hotkeys = true;
    let run_result =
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
                    canvas.present(out, Rect::new(dx, dy, dw, dh));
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
            let app = app.as_mut().expect("backend initialization was checked");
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
                dirty |= keyboard_activity;
                app.keyboard(&input);
                if scrolled {
                    let previous_scroll = app.scroll;
                    app.apply(Action::Scroll(input.scroll_delta_y.signum()));
                    dirty |= app.scroll != previous_scroll;
                }
                if clicked {
                    if let Some(p) = input.mouse_position {
                        let x = ((p.x as f32 - dx as f32) / k) as i32;
                        let y = ((p.y as f32 - dy as f32) / k) as i32;
                        if let Some(action) = canvas.hit_at(x, y) {
                            app.apply(action);
                            if matches!(action, Action::AccentSvPicker | Action::AccentHuePicker) {
                                accent_drag = Some(action);
                                dirty |= app.update_accent_picker(action, x, y);
                            }
                            dirty = true;
                        }
                    }
                }
                if input.left_mouse_down {
                    if let (Some(action), Some(p)) = (accent_drag, input.mouse_position) {
                        let x = ((p.x as f32 - dx as f32) / k) as i32;
                        let y = ((p.y as f32 - dy as f32) / k) as i32;
                        dirty |= app.update_accent_picker(action, x, y);
                    }
                }
                if input.left_mouse_released {
                    if let Some(action) = accent_drag.take() {
                        if let Some(p) = input.mouse_position {
                            let x = ((p.x as f32 - dx as f32) / k) as i32;
                            let y = ((p.y as f32 - dy as f32) / k) as i32;
                            let _ = app.update_accent_picker(action, x, y);
                        }
                        app.apply(Action::CommitAccentPicker);
                        dirty = true;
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
            dirty |= app.tick();
            if app.quit_requested {
                app.shutdown();
                return HostRunControl::Exit;
            }
            let mut rendered = false;
            if dirty {
                let native_size = ow == W && oh == H;
                if native_size {
                    // Le framebuffer hôte devient temporairement le framebuffer de travail :
                    // un échange O(1) remplace la copie complète de 5,76 Mo.
                    std::mem::swap(&mut canvas.fb, out);
                }
                pages::render(&mut *canvas, &mut *app);
                if native_size {
                    std::mem::swap(&mut canvas.fb, out);
                } else {
                    if let Err(error) = canvas.sync_present_texture() {
                        eprintln!("Failed to refresh UI presentation texture: {error}");
                    }
                    out.clear(Color::BLACK);
                    canvas.present(out, Rect::new(dx, dy, dw, dh));
                }
                dirty = false;
                rendered = true;
            }
            let control = if app.busy() || canvas.has_pending_covers() {
                // Les sessions NES tournent dans un processus séparé. Dix sondages/s
                // suffisent pour actualiser leur état sans présenter une image inchangée.
                if rendered {
                    HostRunControl::RedrawAfter(Duration::from_millis(100))
                } else {
                    HostRunControl::RedrawAfterWithoutPresent(Duration::from_millis(100))
                }
            } else if rendered {
                HostRunControl::Wait
            } else {
                HostRunControl::WaitWithoutPresent
            };
            ghostengine::Profiler::report_live_if_due();
            control
        });
    if profiling {
        ghostengine::Profiler::finish();
    }
    run_result?;
    Ok(())
}
