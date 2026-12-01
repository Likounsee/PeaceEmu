//! GhostEngine's real-time, native-window 2D stress showcase.
//!
//! Run from the workspace root:
//!   cargo run -p ghostengine --example ghostengine_2d_extreme_showcase --features native-window
//!   cargo run -p ghostengine --example ghostengine_2d_extreme_showcase --features native-window -- --preset extreme --size 1920x1080
//!
//! Presets: normal, high, extreme. Sizes: WIDTHxHEIGHT (for example 1280x720 or 3840x2160).
//! Close the native window to exit. The scene is deliberately CPU-rendered.

use ghostengine::rasterizer::{
    draw_line_aa, draw_pixel, fill_circle, fill_circle_aa, fill_rect_linear_gradient,
};
use ghostengine::{
    draw_text, fill_path_non_zero_aa, stroke_path_aa, Color, DisplayList, DisplayListRenderer,
    FontFace, Gradient, GradientStop, HostEvent, HostRunControl, NativeWindowSurface, Path, Point,
    Rect, StrokeCap, StrokeJoin, StrokeStyle, Texture, TextureFilter, Vector,
};
use std::{
    error::Error,
    f32::consts::{PI, TAU},
    path::PathBuf,
    time::{Duration, Instant},
};

const DEFAULT_WIDTH: u32 = 1440;
const DEFAULT_HEIGHT: u32 = 900;
const FRAME_INTERVAL: Duration = Duration::from_millis(1);

#[derive(Clone, Copy)]
struct Preset {
    name: &'static str,
    particles: usize,
    ribbons: usize,
    orbiters: usize,
    stars: usize,
}

impl Preset {
    fn parse(name: &str) -> Self {
        match name {
            "normal" => Self {
                name: "NORMAL",
                particles: 420,
                ribbons: 5,
                orbiters: 36,
                stars: 420,
            },
            "high" => Self {
                name: "HIGH",
                particles: 1_400,
                ribbons: 11,
                orbiters: 96,
                stars: 1_200,
            },
            _ => Self {
                name: "EXTREME",
                particles: 3_200,
                ribbons: 18,
                orbiters: 180,
                stars: 2_400,
            },
        }
    }
}

fn main() -> Result<(), Box<dyn Error>> {
    let mut preset_name = String::from("extreme");
    let mut profiling = true;
    let mut width = DEFAULT_WIDTH;
    let mut height = DEFAULT_HEIGHT;
    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--preset" => {
                if let Some(value) = args.next() {
                    preset_name = value;
                }
            }
            "--size" => {
                if let Some(value) = args.next() {
                    if let Some((w, h)) = value.split_once('x') {
                        width = w.parse()?;
                        height = h.parse()?;
                    }
                }
            }
            "--no-profile" => profiling = false,
            "--help" | "-h" => {
                println!("GhostEngine 2D Extreme Showcase\n\n--preset normal|high|extreme\n--size WIDTHxHEIGHT\n--no-profile       Disable the live CPU profiler\n\nExample: cargo run -p ghostengine --example ghostengine_2d_extreme_showcase --features native-window -- --preset extreme --size 1920x1080");
                return Ok(());
            }
            _ => {}
        }
    }

    if width < 640 || height < 400 {
        return Err("showcase window must be at least 640x400".into());
    }
    let preset = Preset::parse(&preset_name);
    let background = Gradient::new(vec![
        GradientStop {
            position: 0.0,
            color: Color::rgb(5, 9, 24),
        },
        GradientStop {
            position: 0.48,
            color: Color::rgb(13, 13, 38),
        },
        GradientStop {
            position: 1.0,
            color: Color::rgb(4, 25, 38),
        },
    ])
    .map_err(|error| format!("invalid showcase background gradient: {error:?}"))?;

    let font = find_system_font()
        .and_then(|path| std::fs::read(path).ok())
        .and_then(|bytes| FontFace::from_bytes(&bytes).ok());

    // A small procedural sprite is recorded once into a retained display list.
    // Replaying it every frame exercises texture sampling and command reuse.
    let mut sprite_pixels = Vec::with_capacity(96 * 96);
    for y in 0..96 {
        for x in 0..96 {
            let dx = x as f32 - 47.5;
            let dy = y as f32 - 47.5;
            let radius = dx.hypot(dy);
            let angle = dy.atan2(dx);
            let ring = (radius - 29.0).abs();
            let pulse = (angle * 8.0 + radius * 0.18).sin() * 0.5 + 0.5;
            let alpha = if radius > 45.0 {
                0
            } else {
                (35.0 + pulse * 180.0 + (1.0 - (ring / 5.0).min(1.0)) * 40.0).clamp(0.0, 255.0)
                    as u8
            };
            sprite_pixels.push(Color::rgba(
                (45.0 + pulse * 65.0) as u8,
                (145.0 + pulse * 80.0) as u8,
                255,
                alpha,
            ));
        }
    }
    let sprite = Texture::new(96, 96, sprite_pixels)
        .map_err(|error| format!("could not create showcase sprite: {error:?}"))?;
    let mut overlay = DisplayList::new();
    let sprite_x = width.saturating_sub(190);
    overlay.fill_rect(
        Rect::new(sprite_x.saturating_sub(12), 22, 168, 126),
        Color::rgba(7, 17, 38, 205),
    );
    overlay.draw_texture(
        sprite,
        Rect::new(sprite_x + 24, 36, 96, 96),
        TextureFilter::Bilinear,
    );
    let mut overlay_renderer = DisplayListRenderer::new();
    let start = Instant::now();
    let mut last_frame = Instant::now();
    let mut frame_times = [0.0_f64; 120];
    let mut frame_cursor = 0_usize;
    let mut frame_count = 0_u64;

    if profiling {
        ghostengine::Profiler::start();
    }

    println!(
        "GhostEngine 2D Showcase — {} — {}x{} — {} particles",
        preset.name, width, height, preset.particles
    );

    NativeWindowSurface::run_with_host_events_control(
        "GhostEngine | 2D Extreme Showcase",
        width,
        height,
        move |fb, events, _clipboard| {
            if events
                .iter()
                .any(|event| matches!(event, HostEvent::CloseRequested))
            {
                return HostRunControl::Exit;
            }

            let _profile_scope_frame_callback = ghostengine::profile_scope!("stage.frame_callback");
            let frame_start = Instant::now();
            let elapsed = start.elapsed().as_secs_f32();
            let w = fb.width();
            let h = fb.height();
            let scale = (w.min(h) as f32 / 900.0).clamp(0.55, 2.5);
            let cx = w as f32 * 0.5;
            let cy = h as f32 * 0.49;
            let center = Point::new(cx as i32, cy as i32);

            let _profile_scope_background = ghostengine::profile_scope!("stage.background");
            fb.clear(Color::rgb(5, 9, 24));
            fill_rect_linear_gradient(
                fb,
                Rect::new(0, 0, w, h),
                Vector::new(0.0, 0.0),
                Vector::new(w as f32, h as f32),
                &background,
            );

            drop(_profile_scope_background);

            // Deep-space starfield: deterministic, subtly twinkling points.
            let _profile_scope_starfield = ghostengine::profile_scope!("stage.starfield");
            for i in 0..preset.stars {
                let seed = i as u32;
                let x = hash(seed.wrapping_mul(17).wrapping_add(3)) % w.max(1);
                let y = hash(seed.wrapping_mul(31).wrapping_add(11)) % h.max(1);
                let twinkle =
                    (elapsed * (0.7 + (seed % 19) as f32 * 0.07) + seed as f32 * 0.13).sin() * 0.5
                        + 0.5;
                let alpha = (55.0 + twinkle * 180.0) as u8;
                // A star is a single sample: blending it through the general
                // anti-aliased line rasterizer adds clipping and coverage work
                // without improving its appearance. Precompose its brightness
                // and write one opaque pixel instead.
                let c = Color::rgb(
                    (135_u16 * u16::from(alpha) / 255) as u8,
                    (190_u16 * u16::from(alpha) / 255) as u8,
                    alpha,
                );
                draw_pixel(fb, Point::new(x as i32, y as i32), c);
            }

            drop(_profile_scope_starfield);

            // Atmospheric glow and the central reactor's concentric energy shell.
            let _profile_scope_atmospheric_glow =
                ghostengine::profile_scope!("stage.atmospheric_glow");
            let glow_radius = (155.0 + elapsed.sin() * 12.0) * scale;
            for layer in (1..=7).rev() {
                let radius = glow_radius * layer as f32 / 7.0;
                let alpha = (5 + (8 - layer) * 2) as u8;
                fill_circle_aa(fb, center, radius as u32, Color::rgba(25, 110, 255, alpha));
            }
            drop(_profile_scope_atmospheric_glow);

            let _profile_scope_reactor_arcs = ghostengine::profile_scope!("stage.reactor_arcs");
            for ring in 0..9 {
                let radius = (72.0 + ring as f32 * 19.0) * scale;
                let rotation =
                    elapsed * (0.18 + ring as f32 * 0.035) * if ring % 2 == 0 { 1.0 } else { -1.0 };
                let span = if ring % 3 == 0 { PI * 1.55 } else { PI * 1.15 };
                draw_arc_polyline(
                    fb,
                    center,
                    radius,
                    rotation,
                    rotation + span,
                    Color::rgba(
                        55 + ring as u8 * 12,
                        150 + ring as u8 * 8,
                        255,
                        150 + (ring % 3) as u8 * 30,
                    ),
                );
                draw_arc_polyline(
                    fb,
                    center,
                    radius + 4.0 * scale,
                    rotation + PI,
                    rotation + PI + span * 0.24,
                    Color::rgba(255, 115, 80, 175),
                );
            }

            drop(_profile_scope_reactor_arcs);

            // Animated Bézier energy ribbons stress path flattening, AA fills and strokes.
            let _profile_scope_vector_ribbons = ghostengine::profile_scope!("stage.vector_ribbons");
            for ribbon in 0..preset.ribbons {
                let phase = elapsed * (0.28 + ribbon as f32 * 0.021)
                    + ribbon as f32 * TAU / preset.ribbons as f32;
                let orbit = (205.0 + (ribbon % 4) as f32 * 22.0) * scale;
                let mut path = Path::new();
                path.move_to(Vector::new(
                    cx + phase.cos() * orbit,
                    cy + phase.sin() * orbit * 0.58,
                ));
                path.cubic_to(
                    Vector::new(
                        cx + (phase + 1.4).cos() * orbit * 1.42,
                        cy + (phase + 1.4).sin() * orbit * 0.95,
                    ),
                    Vector::new(
                        cx + (phase + 2.7).cos() * orbit * 0.88,
                        cy + (phase + 2.7).sin() * orbit * 1.12,
                    ),
                    Vector::new(
                        cx + (phase + 3.8).cos() * orbit,
                        cy + (phase + 3.8).sin() * orbit * 0.58,
                    ),
                );
                let hue = (ribbon * 17) as u8;
                let color = Color::rgba(60 + hue / 3, 110 + hue / 2, 255, 34);
                let _ = fill_path_non_zero_aa(fb, &path, color, 0.45);
                let _ = stroke_path_aa(
                    fb,
                    &path,
                    ghostengine::Transform2D::IDENTITY,
                    StrokeStyle::new(1.0 + scale)
                        .with_cap(StrokeCap::Round)
                        .with_join(StrokeJoin::Round),
                    Color::rgba(90, 205, 255, 105),
                    0.45,
                );
            }

            drop(_profile_scope_vector_ribbons);

            // Particle vortex: independent orbital frequencies prevent a static pattern.
            let _profile_scope_particles = ghostengine::profile_scope!("stage.particles");
            for i in 0..preset.particles {
                let seed = i as f32;
                let phase = seed * 2.399_963 + elapsed * (0.32 + (i % 23) as f32 * 0.012);
                let band = (i % 17) as f32;
                let radius = (110.0 + band * 11.0 + (elapsed * 1.7 + seed).sin() * 17.0) * scale;
                let eccentricity = 0.48 + (i % 7) as f32 * 0.065;
                let x = cx + phase.cos() * radius;
                let y = cy + phase.sin() * radius * eccentricity;
                let size = 1 + (i % 3) as u32;
                let pulse = (elapsed * 2.0 + seed * 0.19).sin() * 0.5 + 0.5;
                let color = if i % 9 == 0 {
                    Color::rgba(255, 160, 95, (130.0 + pulse * 120.0) as u8)
                } else {
                    Color::rgba(
                        70,
                        (155.0 + pulse * 85.0) as u8,
                        255,
                        (100.0 + pulse * 145.0) as u8,
                    )
                };
                // The vortex contains thousands of tiny particles. Their
                // sub-4px silhouettes do not benefit enough from 4x4 AA to
                // justify the per-pixel coverage buffer and blending path.
                // Precompose against the scene's dark-space base and use the
                // fast solid-circle rasterizer for this deliberately stylized
                // particle layer.
                let base = Color::rgb(8, 12, 30);
                let alpha = u16::from(color.a);
                let opaque = Color::rgb(
                    ((u16::from(color.r) * alpha + u16::from(base.r) * (255 - alpha)) / 255) as u8,
                    ((u16::from(color.g) * alpha + u16::from(base.g) * (255 - alpha)) / 255) as u8,
                    ((u16::from(color.b) * alpha + u16::from(base.b) * (255 - alpha)) / 255) as u8,
                );
                if size == 1 {
                    draw_pixel(fb, Point::new(x as i32, y as i32), opaque);
                } else {
                    fill_circle(fb, Point::new(x as i32, y as i32), size, opaque);
                }
            }

            drop(_profile_scope_particles);

            // Orbiting beacons and their trails.
            let _profile_scope_orbiters = ghostengine::profile_scope!("stage.orbiters");
            for i in 0..preset.orbiters {
                let phase = elapsed * (0.45 + (i % 13) as f32 * 0.035)
                    + i as f32 * TAU / preset.orbiters as f32;
                let orbit = (245.0 + (i % 5) as f32 * 29.0) * scale;
                let x = cx + phase.cos() * orbit;
                let y = cy + phase.sin() * orbit * 0.56;
                let tail_x = cx + (phase - 0.11).cos() * orbit;
                let tail_y = cy + (phase - 0.11).sin() * orbit * 0.56;
                draw_line_aa(
                    fb,
                    Point::new(tail_x as i32, tail_y as i32),
                    Point::new(x as i32, y as i32),
                    Color::rgba(80, 190, 255, 100),
                );
                fill_circle_aa(
                    fb,
                    Point::new(x as i32, y as i32),
                    (2.0 * scale).max(1.0) as u32,
                    if i % 4 == 0 {
                        Color::rgb(255, 185, 105)
                    } else {
                        Color::rgb(125, 225, 255)
                    },
                );
            }

            drop(_profile_scope_orbiters);

            // A rotating geometric crown around the reactor.
            let _profile_scope_geometric_crown =
                ghostengine::profile_scope!("stage.geometric_crown");
            for i in 0..24 {
                let a = elapsed * (0.22 + (i % 3) as f32 * 0.08) + i as f32 * TAU / 24.0;
                let r = (315.0 + (i % 4) as f32 * 12.0) * scale;
                let p = Point::new((cx + a.cos() * r) as i32, (cy + a.sin() * r * 0.62) as i32);
                let q = Point::new(
                    (cx + (a + 0.08).cos() * (r + 13.0 * scale)) as i32,
                    (cy + (a + 0.08).sin() * (r + 13.0 * scale) * 0.62) as i32,
                );
                draw_line_aa(fb, p, q, Color::rgba(110, 225, 255, 190));
                fill_circle_aa(fb, p, (3.0 * scale) as u32, Color::rgb(95, 205, 255));
            }

            drop(_profile_scope_geometric_crown);

            // Crisp reactor core with nested highlights.
            let _profile_scope_reactor_core = ghostengine::profile_scope!("stage.reactor_core");
            fill_circle_aa(
                fb,
                center,
                (43.0 * scale) as u32,
                Color::rgba(25, 105, 210, 220),
            );
            fill_circle_aa(
                fb,
                center,
                (31.0 * scale) as u32,
                Color::rgba(45, 180, 255, 240),
            );
            fill_circle_aa(
                fb,
                center,
                (19.0 * scale) as u32,
                Color::rgba(195, 245, 255, 245),
            );
            fill_circle_aa(
                fb,
                Point::new((cx - 7.0 * scale) as i32, (cy - 8.0 * scale) as i32),
                (6.0 * scale) as u32,
                Color::WHITE,
            );

            drop(_profile_scope_reactor_core);

            // Replay the retained display list with a bilinear procedural texture sprite.
            let _profile_scope_display_list = ghostengine::profile_scope!("stage.display_list");
            overlay_renderer.replay(&overlay, fb);

            drop(_profile_scope_display_list);

            // Side panels: high-contrast live telemetry over the animated scene.
            let _profile_scope_hud = ghostengine::profile_scope!("stage.hud");
            let panel_w = (260.0 * scale).clamp(210.0, 320.0) as u32;
            let panel_h = (158.0 * scale).clamp(130.0, 190.0) as u32;
            let panel_x = 22;
            let panel_y = 22;
            ghostengine::rasterizer::fill_rounded_rect_aa(
                fb,
                Rect::new(panel_x, panel_y, panel_w, panel_h),
                (13.0 * scale) as u32,
                Color::rgba(7, 17, 38, 225),
            );
            ghostengine::rasterizer::draw_rounded_rect_aa(
                fb,
                Rect::new(panel_x, panel_y, panel_w, panel_h),
                (13.0 * scale) as u32,
                Color::rgba(65, 165, 255, 180),
            );

            drop(_profile_scope_hud);

            let render_ms = frame_start.elapsed().as_secs_f64() * 1000.0;
            let total_frame_ms = last_frame.elapsed().as_secs_f64() * 1000.0;
            last_frame = Instant::now();
            frame_times[frame_cursor] = total_frame_ms;
            frame_cursor = (frame_cursor + 1) % frame_times.len();
            frame_count += 1;
            let samples = frame_count.min(frame_times.len() as u64) as usize;
            let avg_ms = frame_times.iter().take(samples).sum::<f64>() / samples as f64;
            let fps = if avg_ms > 0.0 { 1000.0 / avg_ms } else { 0.0 };

            if let Some(font) = font.as_ref() {
                let white = Color::rgb(230, 243, 255);
                let muted = Color::rgb(115, 170, 210);
                let line = (20.0 * scale) as i32;
                let tx = panel_x as i32 + (15.0 * scale) as i32;
                let mut ty = panel_y as i32 + (25.0 * scale) as i32;
                draw_text(
                    fb,
                    font,
                    "GHOSTENGINE // 2D EXTREME",
                    Point::new(tx, ty),
                    14.0 * scale,
                    white,
                );
                ty += line + 2;
                draw_text(
                    fb,
                    font,
                    &format!("PROFILE  {}", preset.name),
                    Point::new(tx, ty),
                    11.0 * scale,
                    muted,
                );
                ty += line;
                draw_text(
                    fb,
                    font,
                    &format!("FPS      {:>7.1}", fps),
                    Point::new(tx, ty),
                    12.0 * scale,
                    white,
                );
                ty += line;
                draw_text(
                    fb,
                    font,
                    &format!("FRAME    {:>7.2} ms", avg_ms),
                    Point::new(tx, ty),
                    12.0 * scale,
                    white,
                );
                ty += line;
                draw_text(
                    fb,
                    font,
                    &format!("RENDER   {:>7.2} ms", render_ms),
                    Point::new(tx, ty),
                    12.0 * scale,
                    white,
                );
                ty += line;
                draw_text(
                    fb,
                    font,
                    &format!("PARTICLES {:>6}", preset.particles),
                    Point::new(tx, ty),
                    11.0 * scale,
                    muted,
                );
            }

            // Bottom-right signature and scene clock.
            let clock = format!("LIVE CPU RENDER  |  {:05.1}s", elapsed);
            if let Some(font) = font.as_ref() {
                draw_text(
                    fb,
                    font,
                    &clock,
                    Point::new(
                        (w as i32 - (clock.len() as f32 * 8.0 * scale) as i32 - 24).max(8),
                        h as i32 - 22,
                    ),
                    11.0 * scale,
                    Color::rgba(135, 195, 230, 210),
                );
            }

            if profiling {
                ghostengine::Profiler::report_live_if_due();
            }
            HostRunControl::RedrawAfter(FRAME_INTERVAL)
        },
    )?;
    if profiling {
        ghostengine::Profiler::finish();
    }
    Ok(())
}

/// Draws a smooth-looking arc as a bounded number of antialiased line segments.
/// The general 4x4 arc rasterizer is intentionally avoided in this showcase:
/// its per-pixel angular supersampling is excessive for thin decorative rings.
fn draw_arc_polyline(
    target: &mut ghostengine::Framebuffer,
    center: Point,
    radius: f32,
    start_angle: f32,
    end_angle: f32,
    color: Color,
) {
    let sweep = (end_angle - start_angle).abs();
    let segments = ((radius * sweep / 5.0).ceil() as usize).clamp(12, 96);
    let mut previous = Point::new(
        (center.x as f32 + start_angle.cos() * radius).round() as i32,
        (center.y as f32 + start_angle.sin() * radius).round() as i32,
    );
    for segment in 1..=segments {
        let angle = start_angle + (end_angle - start_angle) * segment as f32 / segments as f32;
        let next = Point::new(
            (center.x as f32 + angle.cos() * radius).round() as i32,
            (center.y as f32 + angle.sin() * radius).round() as i32,
        );
        draw_line_aa(target, previous, next, color);
        previous = next;
    }
}

fn hash(mut value: u32) -> u32 {
    value ^= value >> 16;
    value = value.wrapping_mul(0x7feb_352d);
    value ^= value >> 15;
    value = value.wrapping_mul(0x846c_a68b);
    value ^ (value >> 16)
}

fn find_system_font() -> Option<PathBuf> {
    [
        PathBuf::from("C:/Windows/Fonts/segoeui.ttf"),
        PathBuf::from("C:/Windows/Fonts/arial.ttf"),
        PathBuf::from("/System/Library/Fonts/Supplemental/Arial.ttf"),
        PathBuf::from("/System/Library/Fonts/SFNS.ttf"),
        PathBuf::from("/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf"),
        PathBuf::from("/usr/share/fonts/truetype/liberation2/LiberationSans-Regular.ttf"),
    ]
    .into_iter()
    .find(|path| path.is_file())
}
