//! Compile-time and manual smoke probe for the GhostEngine 2D V1 host.
//!
//! Run with:
//! cargo run --manifest-path PeaceEmu/crates/desktop/Cargo.toml --example ghostengine_host_probe

use ghostengine::prelude::{fill_rect, Color, DesktopHost, HostEvent, HostRunControl, Rect};
use std::time::Duration;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    DesktopHost::run_with_host_events_control(
        "PeaceEmu — GhostEngine 2D V1 probe",
        1280,
        720,
        |framebuffer, events, _clipboard| {
            if events
                .iter()
                .any(|event| matches!(event, HostEvent::CloseRequested))
            {
                return HostRunControl::Exit;
            }

            framebuffer.clear(Color::rgb(18, 22, 32));
            fill_rect(
                framebuffer,
                Rect::new(48, 48, 420, 120),
                Color::rgb(52, 112, 190),
            );

            // Keep the probe animated/paced until the native close event.
            HostRunControl::RedrawAfter(Duration::from_millis(16))
        },
    )?;

    Ok(())
}
