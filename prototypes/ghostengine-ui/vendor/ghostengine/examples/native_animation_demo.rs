//! Native animation demo using the callback-driven host runner.
//!
//! Run with: cargo run -p ghostengine --example native_animation_demo --features native-window

use ghostengine::rasterizer::{draw_circle, fill_rect};
use ghostengine::{Color, DesktopHost, HostEvent, HostRunControl, Point, Rect};
use std::{
    error::Error,
    time::{Duration, Instant},
};

const WIDTH: u32 = 800;
const HEIGHT: u32 = 480;
const FRAME_INTERVAL: Duration = Duration::from_millis(16);
const RECTANGLE_SPEED_PX_PER_SECOND: f64 = 250.0;

fn main() -> Result<(), Box<dyn Error>> {
    let animation_start = Instant::now();

    DesktopHost::run_with_host_events_control(
        "GhostEngine — native animation",
        WIDTH,
        HEIGHT,
        move |framebuffer, events, _clipboard| {
            if events
                .iter()
                .any(|event| matches!(event, HostEvent::CloseRequested))
            {
                return HostRunControl::Exit;
            }

            framebuffer.clear(Color::rgb(16, 20, 30));
            let travel = framebuffer.width().saturating_sub(96).max(1);
            // Derive position from elapsed time, not callback count: native
            // input events can request extra redraws on some platforms.
            let elapsed_seconds = animation_start.elapsed().as_secs_f64();
            let distance = (elapsed_seconds * RECTANGLE_SPEED_PX_PER_SECOND) as u64;
            let x = (distance % u64::from(travel)) as u32;
            let center_y = framebuffer.height() / 2;
            fill_rect(
                framebuffer,
                Rect::new(x, center_y.saturating_sub(24), 64, 48),
                Color::rgb(70, 170, 245),
            );
            draw_circle(
                framebuffer,
                Point::new(
                    (framebuffer.width() / 2) as i32,
                    (framebuffer.height() / 2) as i32,
                ),
                18,
                Color::rgb(245, 185, 75),
            );

            HostRunControl::RedrawAfter(FRAME_INTERVAL)
        },
    )?;

    Ok(())
}
