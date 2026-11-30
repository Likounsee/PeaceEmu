//! Interactive GhostEngine 2D V1 UI integration probe for PeaceEmu.
//!
//! This exercises the retained native component tree, input routing and
//! framebuffer presentation before the production desktop screens are ported.
//! Run with:
//! cargo run --manifest-path PeaceEmu/crates/desktop/Cargo.toml --example ghostengine_host_probe

use ghostengine::{
    ComponentId, ComponentTree, DesktopHost, FontFace, HostEvent, HostRunControl, InputState,
    Insets, LayoutDirection, LayoutItem, Rect, StackLayout, UiComponent, UiTheme,
};
use std::{error::Error, fs, path::PathBuf};

const HOME: ComponentId = ComponentId(10);
const LIBRARY: ComponentId = ComponentId(11);
const SESSIONS: ComponentId = ComponentId(12);
const SETTINGS: ComponentId = ComponentId(13);
const HEADING: ComponentId = ComponentId(20);
const DESCRIPTION: ComponentId = ComponentId(21);
const STATUS: ComponentId = ComponentId(22);

fn main() -> Result<(), Box<dyn Error>> {
    let font_path = std::env::args_os()
        .nth(1)
        .map(PathBuf::from)
        .or_else(find_system_font)
        .ok_or("No system TTF font found; pass a .ttf path as the first argument")?;
    let font_data = fs::read(font_path)?;
    let font = FontFace::from_bytes(&font_data)
        .map_err(|error| format!("Could not load PeaceEmu UI font: {error}"))?;

    let mut tree = ComponentTree::new(vec![UiComponent::panel(
        ComponentId(0),
        StackLayout::new(LayoutDirection::Vertical)
            .with_padding(Insets::all(28))
            .with_gap(16),
    )
    .with_layout_item(LayoutItem::flexible())
    .with_children(vec![
        UiComponent::label(ComponentId(1), "PeaceEmu").with_layout_item(LayoutItem::fixed(48)),
        UiComponent::label(
            ComponentId(2),
            "GhostEngine 2D V1 · native desktop integration preview",
        )
        .with_layout_item(LayoutItem::fixed(36)),
        UiComponent::button(HOME, "Accueil").with_layout_item(LayoutItem::fixed(44)),
        UiComponent::button(LIBRARY, "Bibliothèque").with_layout_item(LayoutItem::fixed(44)),
        UiComponent::button(SESSIONS, "Sessions").with_layout_item(LayoutItem::fixed(44)),
        UiComponent::button(SETTINGS, "Paramètres").with_layout_item(LayoutItem::fixed(44)),
        UiComponent::label(HEADING, "Accueil").with_layout_item(LayoutItem::fixed(42)),
        UiComponent::label(
            DESCRIPTION,
            "Le rendu et les interactions de cette fenêtre sont assurés par GhostEngine.",
        )
        .with_layout_item(LayoutItem::flexible()),
        UiComponent::label(
            STATUS,
            "Prêt · sélectionne une page pour tester les interactions.",
        )
        .with_layout_item(LayoutItem::fixed(52)),
    ])]);
    let theme = UiTheme::default();

    DesktopHost::run_with_host_events_control(
        "PeaceEmu — GhostEngine 2D V1",
        1280,
        720,
        move |framebuffer, host_events, clipboard| {
            let mut input = InputState::default();
            for event in host_events {
                match event {
                    HostEvent::CloseRequested => return HostRunControl::Exit,
                    HostEvent::Input(next_input) => input = next_input,
                    HostEvent::Resized { .. }
                    | HostEvent::ScaleFactorChanged { .. }
                    | HostEvent::FocusChanged { .. }
                    | HostEvent::RedrawRequested => {}
                }
            }
            if input.escape_down {
                return HostRunControl::Exit;
            }

            let bounds = Rect::new(0, 0, framebuffer.width(), framebuffer.height());
            let events =
                tree.handle_window_input_with_text_font(bounds, &input, Some((&font, 19.0)));
            if let Some(action) = events.clipboard_action {
                if let Err(error) = clipboard.resolve(&action) {
                    if let Some(status) = tree.find_mut(STATUS) {
                        status.set_text(format!("Erreur presse-papiers : {error}"));
                    }
                }
            }

            let selected = match events.activated {
                Some(HOME) => Some(("Accueil", "Bienvenue dans PeaceEmu.")),
                Some(LIBRARY) => Some((
                    "Bibliothèque",
                    "Cette page accueillera la bibliothèque et l'import des jeux.",
                )),
                Some(SESSIONS) => Some((
                    "Sessions",
                    "Cette page accueillera le contrôle des sessions d'émulation.",
                )),
                Some(SETTINGS) => Some((
                    "Paramètres",
                    "Cette page accueillera les réglages de PeaceEmu.",
                )),
                _ => None,
            };
            if let Some((heading, description)) = selected {
                if let Some(label) = tree.find_mut(HEADING) {
                    label.set_text(heading);
                }
                if let Some(label) = tree.find_mut(DESCRIPTION) {
                    label.set_text(description);
                }
                if let Some(label) = tree.find_mut(STATUS) {
                    label.set_text(format!("Page active : {heading}"));
                }
            }

            framebuffer.clear(ghostengine::Color::rgb(18, 22, 32));
            tree.render(framebuffer, bounds, &font, 19.0, &theme);
            HostRunControl::Wait
        },
    )?;
    Ok(())
}

fn find_system_font() -> Option<PathBuf> {
    [
        PathBuf::from("C:/Windows/Fonts/segoeui.ttf"),
        PathBuf::from("C:/Windows/Fonts/arial.ttf"),
        PathBuf::from("/System/Library/Fonts/Supplemental/Arial.ttf"),
        PathBuf::from("/System/Library/Fonts/Supplemental/Helvetica.ttf"),
        PathBuf::from("/System/Library/Fonts/SFNS.ttf"),
        PathBuf::from("/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf"),
        PathBuf::from("/usr/share/fonts/truetype/liberation2/LiberationSans-Regular.ttf"),
    ]
    .into_iter()
    .find(|path| path.is_file())
}
