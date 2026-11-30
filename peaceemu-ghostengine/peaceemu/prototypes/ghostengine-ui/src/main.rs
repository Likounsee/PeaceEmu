#![forbid(unsafe_code)]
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
mod pages;
#[cfg(test)]
mod tests;

use backend::{Action, Backend};
use draw::{Canvas, H, W};
use ghostengine::*;
use std::time::Duration;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    // --config <fichier> : utiliser une autre configuration que celle de PeaceEmu.
    let config = match args.iter().position(|a| a == "--config") {
        Some(i) => Some(args.get(i + 1).ok_or("--config attend un chemin")?.into()),
        None => preferences::config_file_path(),
    };
    let mut app = Backend::new(config);
    let mut canvas = Canvas::new()?;
    let mut dirty = true;
    DesktopHost::run_with_host_events_control("PeaceEmu", W, H, move |out, events, clipboard| {
        let mut inputs = Vec::new();
        let mut close = false;
        for event in events {
            match event {
                HostEvent::CloseRequested => close = true,
                HostEvent::Input(input) => inputs.push(input),
                _ => dirty = true,
            }
        }
        if close {
            app.shutdown();
            return HostRunControl::Exit;
        }
        let (ow, oh) = (out.width().max(1), out.height().max(1));
        let k = (ow as f32 / W as f32).min(oh as f32 / H as f32);
        let (dw, dh) = (((W as f32 * k) as u32).max(1), ((H as f32 * k) as u32).max(1));
        let (dx, dy) = (ow.saturating_sub(dw) / 2, oh.saturating_sub(dh) / 2);
        for input in inputs {
            dirty = true;
            app.keyboard(&input);
            if input.scroll_delta_y != 0 {
                app.apply(Action::Scroll(input.scroll_delta_y.signum()));
            }
            if input.left_mouse_pressed {
                if let Some(p) = input.mouse_position {
                    let x = ((p.x as f32 - dx as f32) / k) as i32;
                    let y = ((p.y as f32 - dy as f32) / k) as i32;
                    if let Some(action) = canvas.hit_at(x, y) {
                        app.apply(action);
                        // les zones cliquables doivent suivre la nouvelle page
                        pages::render(&mut canvas, &mut app);
                    }
                }
            }
        }
        if let Some(text) = app.copy_request.take() {
            app.message = match clipboard.resolve(&ClipboardAction::Copy(text)) {
                Ok(_) => "Diagnostic copié dans le presse-papiers.".into(),
                Err(error) => format!("Copie impossible : {error}"),
            };
            dirty = true;
        }
        dirty |= app.tick();
        if dirty {
            pages::render(&mut canvas, &mut app);
            dirty = false;
        }
        out.clear(Color::BLACK);
        canvas.present(out, Rect::new(dx, dy, dw, dh));
        if app.busy() {
            HostRunControl::RedrawAfter(Duration::from_millis(200))
        } else {
            HostRunControl::Wait
        }
    })?;
    Ok(())
}
