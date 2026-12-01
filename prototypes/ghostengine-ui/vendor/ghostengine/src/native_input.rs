//! Native keyboard, text, IME and clipboard input for desktop applications.
//!
//! This adapter consumes events from winit, which delegates keyboard layout,
//! text input and IME handling to the active Windows, Linux or macOS window system.
//! It does not render or create a graphics context: applications continue to
//! render into GhostEngine's CPU framebuffer.
//!
//! Enable with the `native-input` Cargo feature. Applications using this
//! adapter should forward each `WindowEvent` for their window to
//! `process_window_event`, then pass `take_frame()` to
//! `ComponentTree::handle_window_input`.

use crate::{
    input::{ClickTracker, InputState},
    ClipboardAction, Point, TextInputEvent,
};
use arboard::Clipboard;
use std::{error::Error, fmt, mem};
use winit::{
    event::{ElementState, Ime, MouseButton, MouseScrollDelta, WindowEvent},
    keyboard::{Key, KeyCode, ModifiersState, NamedKey, PhysicalKey},
};

/// Stateful adapter from native window events to GhostEngine input frames.
#[derive(Debug, Default)]
pub struct NativeInputAdapter {
    frame: InputState,
    mouse_position: Option<Point>,
    left_mouse_down: bool,
    right_mouse_down: bool,
    shift_down: bool,
    control_down: bool,
    super_down: bool,
    alt_down: bool,
    escape_down: bool,
    ime_composing: bool,
    left_click_tracker: ClickTracker,
}

impl NativeInputAdapter {
    /// Creates an empty adapter. Call this once per native window.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Feeds one event received for the application's winit window.
    ///
    /// Events are accumulated until `take_frame` is called. Modifier and
    /// pointer state persist between frames; key edges and text events do not.
    pub fn process_window_event(&mut self, event: &WindowEvent) {
        match event {
            WindowEvent::ModifiersChanged(modifiers) => {
                self.update_modifiers(modifiers.state());
            }
            WindowEvent::CursorMoved { position, .. } => {
                self.mouse_position = Some(Point::new(
                    clamp_coordinate(position.x),
                    clamp_coordinate(position.y),
                ));
            }
            WindowEvent::CursorLeft { .. } => {
                self.mouse_position = None;
            }
            WindowEvent::MouseWheel { delta, .. } => {
                self.frame.scroll_delta_x = self
                    .frame
                    .scroll_delta_x
                    .saturating_add(scroll_delta_x_to_pixels(delta));
                self.frame.scroll_delta_y = self
                    .frame
                    .scroll_delta_y
                    .saturating_add(scroll_delta_to_pixels(delta));
            }
            WindowEvent::MouseInput {
                state,
                button: MouseButton::Right,
                ..
            } => {
                let down = *state == ElementState::Pressed;
                if down && !self.right_mouse_down {
                    self.frame.right_mouse_pressed = true;
                }
                self.right_mouse_down = down;
            }
            WindowEvent::MouseInput {
                state,
                button: MouseButton::Left,
                ..
            } => {
                let down = *state == ElementState::Pressed;
                if down != self.left_mouse_down {
                    if down {
                        self.frame.left_mouse_pressed = true;
                        self.frame.left_click_count =
                            self.left_click_tracker.record(self.mouse_position);
                    } else {
                        self.frame.left_mouse_released = true;
                    }
                }
                self.left_mouse_down = down;
            }
            WindowEvent::KeyboardInput { event, .. } => {
                self.process_keyboard_event(event);
            }
            WindowEvent::Ime(ime_event) => match ime_event {
                // Enabling IME only makes composition available; it does not mean
                // that every subsequent key press belongs to an active composition.
                Ime::Enabled => {}
                Ime::Preedit(text, _) => {
                    self.ime_composing = !text.is_empty();
                    self.frame
                        .text_events
                        .push(TextInputEvent::CompositionUpdate(text.clone()));
                }
                Ime::Commit(text) => {
                    self.ime_composing = false;
                    self.frame
                        .text_events
                        .push(TextInputEvent::CompositionCommit(text.clone()));
                }
                Ime::Disabled => {
                    self.ime_composing = false;
                    self.frame
                        .text_events
                        .push(TextInputEvent::CompositionCancel);
                }
            },
            WindowEvent::Focused(false) => {
                let left_mouse_was_down = self.left_mouse_down;
                self.mouse_position = None;
                self.left_mouse_down = false;
                self.right_mouse_down = false;
                self.shift_down = false;
                self.control_down = false;
                self.super_down = false;
                self.alt_down = false;
                self.escape_down = false;
                self.ime_composing = false;
                self.left_click_tracker = ClickTracker::default();

                // Discard key, pointer and text edges accumulated before focus
                // was lost. They must not be replayed when the window regains
                // focus. Preserve the release edge if focus loss released a
                // held left mouse button.
                self.frame = InputState {
                    left_mouse_released: left_mouse_was_down,
                    text_events: vec![TextInputEvent::CompositionCancel],
                    ..InputState::default()
                };
            }
            _ => {}
        }
    }

    /// Returns the accumulated frame and resets transient events.
    #[must_use]
    pub fn take_frame(&mut self) -> InputState {
        let mut frame = mem::take(&mut self.frame);
        frame.mouse_position = self.mouse_position;
        frame.left_mouse_down = self.left_mouse_down;
        frame.right_mouse_down = self.right_mouse_down;
        frame.shift_down = self.shift_down;
        frame.control_down = self.control_down;
        frame.super_down = self.super_down;
        frame.alt_down = self.alt_down;
        frame.escape_down = self.escape_down;
        frame
    }

    fn update_modifiers(&mut self, modifiers: ModifiersState) {
        self.shift_down = modifiers.shift_key();
        self.control_down = modifiers.control_key();
        self.super_down = modifiers.super_key();
        self.alt_down = modifiers.alt_key();
    }

    fn process_keyboard_event(&mut self, event: &winit::event::KeyEvent) {
        let pressed = event.state == ElementState::Pressed;
        // Preserve Escape state even when the platform cannot identify its
        // physical key but still supplies the semantic logical key.
        if matches!(&event.logical_key, Key::Named(NamedKey::Escape)) {
            self.escape_down = pressed;
        }
        if let PhysicalKey::Code(code) = event.physical_key {
            if code == KeyCode::Escape {
                self.escape_down = pressed;
            }
            if pressed {
                apply_key_code(
                    code,
                    self.control_down || self.super_down,
                    self.shift_down,
                    &mut self.frame,
                );
                self.frame.control_down = self.control_down;
                self.frame.super_down = self.super_down;
            }
        }

        if !pressed {
            return;
        }

        if let Key::Character(value) = &event.logical_key {
            if let Some(character) = value
                .chars()
                .find(|character| character.is_ascii_alphanumeric())
            {
                self.frame
                    .shortcut_keys
                    .push(character.to_ascii_lowercase());
            }
        }

        // Some platform keyboard backends can report an unidentified physical
        // key while still providing its semantic meaning. Prefer the physical
        // mapping above, but retain editing/navigation through the logical key.
        apply_logical_key(
            &event.logical_key,
            self.control_down || self.super_down,
            &mut self.frame,
        );

        // KeyEvent::text is produced using the active OS keyboard layout. It
        // therefore supports AZERTY/QWERTY and composed characters, unlike
        // translating physical key positions into ASCII characters.
        // Only character keys (and Space) may produce text. Named editing
        // keys such as Backspace can expose control-character text on some
        // platform backends; inserting that value renders as an unknown glyph.
        let is_text_key = accepts_text(&event.logical_key);
        if is_text_key
            && should_insert_key_text(
                self.ime_composing,
                self.control_down,
                self.super_down,
                self.alt_down,
            )
        {
            if let Some(text) = event.text.as_deref().and_then(insertable_text) {
                self.frame.text_events.push(TextInputEvent::Insert(text));
            }
        }
    }
}

fn apply_logical_key(key: &Key, control: bool, input: &mut InputState) {
    match key {
        Key::Named(named) => match named {
            NamedKey::Backspace => input.backspace_pressed = true,
            NamedKey::Delete => input.delete_pressed = true,
            NamedKey::ArrowLeft => input.left_pressed = true,
            NamedKey::ArrowRight => input.right_pressed = true,
            NamedKey::ArrowUp => input.up_pressed = true,
            NamedKey::ArrowDown => input.down_pressed = true,
            NamedKey::Insert => input.insert_pressed = true,
            NamedKey::F1 => input.function_key = Some(1),
            NamedKey::F2 => input.function_key = Some(2),
            NamedKey::F3 => input.function_key = Some(3),
            NamedKey::F4 => input.function_key = Some(4),
            NamedKey::F5 => input.function_key = Some(5),
            NamedKey::F6 => input.function_key = Some(6),
            NamedKey::F7 => input.function_key = Some(7),
            NamedKey::F8 => input.function_key = Some(8),
            NamedKey::F9 => input.function_key = Some(9),
            NamedKey::F10 => input.function_key = Some(10),
            NamedKey::F11 => input.function_key = Some(11),
            NamedKey::F12 => input.function_key = Some(12),
            NamedKey::Home => input.home_pressed = true,
            NamedKey::End => input.end_pressed = true,
            NamedKey::PageUp => input.page_up_pressed = true,
            NamedKey::PageDown => input.page_down_pressed = true,
            NamedKey::Enter => input.enter_pressed = true,
            NamedKey::Space => input.space_pressed = true,
            NamedKey::Tab => input.tab_pressed = true,
            _ => {}
        },
        Key::Character(value) if control => {
            // Use the OS-resolved logical key, not a physical US-layout key
            // position. This keeps Ctrl/Command shortcuts correct on AZERTY
            // and other non-US keyboard layouts.
            let mut characters = value.chars();
            let character = characters
                .next()
                .map(|character| character.to_ascii_lowercase());
            if characters.next().is_none() {
                match character {
                    Some('a') => input.select_all_pressed = true,
                    Some('c') => input.copy_pressed = true,
                    Some('x') => input.cut_pressed = true,
                    Some('v') => input.paste_pressed = true,
                    _ => {}
                }
            }
        }
        _ => {}
    }
}

fn accepts_text(key: &Key) -> bool {
    matches!(key, Key::Character(_) | Key::Named(NamedKey::Space))
}

/// Allows ordinary key text whenever no IME composition is actively in progress.
/// Merely enabling the platform IME must not suppress normal Latin keyboard input.
fn should_insert_key_text(
    ime_composing: bool,
    control_down: bool,
    super_down: bool,
    alt_down: bool,
) -> bool {
    !ime_composing && !control_down && !super_down && !alt_down
}

/// Removes control characters from native text and rejects empty insertions.
fn insertable_text(text: &str) -> Option<String> {
    let text: String = text
        .chars()
        .filter(|character| !character.is_control())
        .collect();
    (!text.is_empty()).then_some(text)
}

/// Converts native horizontal wheel movement to the engine's pixel-based scroll unit.
fn scroll_delta_x_to_pixels(delta: &MouseScrollDelta) -> i32 {
    let pixels = match delta {
        // Winit line units are logical columns rather than pixels.
        MouseScrollDelta::LineDelta(x, _) => f64::from(*x) * 48.0,
        MouseScrollDelta::PixelDelta(position) => position.x,
    };
    clamp_coordinate(-pixels)
}

/// Converts native vertical wheel movement to the engine's pixel-based scroll unit.
fn scroll_delta_to_pixels(delta: &MouseScrollDelta) -> i32 {
    let pixels = match delta {
        // Winit line units are logical rows rather than pixels. Keep the
        // conventional 48-pixel line step consistent across desktop hosts.
        MouseScrollDelta::LineDelta(_, y) => f64::from(*y) * 48.0,
        MouseScrollDelta::PixelDelta(position) => position.y,
    };
    clamp_coordinate(-pixels)
}

fn clamp_coordinate(value: f64) -> i32 {
    if !value.is_finite() {
        return 0;
    }
    value
        .round()
        .clamp(f64::from(i32::MIN), f64::from(i32::MAX)) as i32
}

fn apply_key_code(code: KeyCode, control: bool, shift: bool, input: &mut InputState) {
    match code {
        KeyCode::Backspace => input.backspace_pressed = true,
        KeyCode::Delete => input.delete_pressed = true,
        KeyCode::ArrowLeft => input.left_pressed = true,
        KeyCode::ArrowRight => input.right_pressed = true,
        KeyCode::Home => input.home_pressed = true,
        KeyCode::End => input.end_pressed = true,
        KeyCode::PageUp => input.page_up_pressed = true,
        KeyCode::PageDown => input.page_down_pressed = true,
        KeyCode::Enter | KeyCode::NumpadEnter => input.enter_pressed = true,
        KeyCode::Space => input.space_pressed = true,
        KeyCode::Tab => input.tab_pressed = true,
        _ => {}
    }
    input.shift_down = shift;
    input.control_down = control;
}

/// System clipboard access for a native desktop application.
///
/// Clipboard access is deliberately kept outside the renderer and input
/// adapter so applications can choose when to resolve a Copy/Paste request.
pub struct NativeClipboard {
    clipboard: Option<Clipboard>,
}

impl NativeClipboard {
    /// Opens the current user's system clipboard.
    pub fn new() -> Result<Self, NativeClipboardError> {
        Clipboard::new()
            .map(|clipboard| Self {
                clipboard: Some(clipboard),
            })
            .map_err(NativeClipboardError::from)
    }

    /// Creates a clipboard adapter for hosts where clipboard access is absent.
    ///
    /// Native windows use this fallback so an unavailable clipboard never
    /// prevents the window and CPU renderer from starting. Query `is_available`
    /// before advertising clipboard support to application code.
    pub(crate) fn unavailable() -> Self {
        Self { clipboard: None }
    }

    /// Returns whether system clipboard access was initialized successfully.
    #[must_use]
    pub fn is_available(&self) -> bool {
        self.clipboard.is_some()
    }

    /// Retries initialization of the system clipboard after an unavailable session.
    ///
    /// This is useful when a desktop session or clipboard service becomes
    /// available after the native window has already been created. On failure,
    /// the current clipboard state is left unchanged.
    pub fn reconnect(&mut self) -> Result<(), NativeClipboardError> {
        let clipboard = Clipboard::new().map_err(NativeClipboardError::from)?;
        self.clipboard = Some(clipboard);
        Ok(())
    }

    /// Executes a component-tree clipboard request.
    ///
    /// Copy writes the supplied text and returns `Ok(None)`. Paste reads the
    /// current clipboard and returns `Ok(Some(text))` for insertion into the
    /// focused text input. An unavailable system clipboard returns a typed
    /// error without affecting window rendering.
    pub fn resolve(
        &mut self,
        action: &ClipboardAction,
    ) -> Result<Option<String>, NativeClipboardError> {
        let clipboard = self
            .clipboard
            .as_mut()
            .ok_or(NativeClipboardError::Unavailable)?;
        match action {
            ClipboardAction::Copy(text) => {
                clipboard
                    .set_text(text.clone())
                    .map_err(NativeClipboardError::from)?;
                Ok(None)
            }
            ClipboardAction::Paste => clipboard
                .get_text()
                .map(Some)
                .map_err(NativeClipboardError::from),
        }
    }
}

/// Error returned when the native system clipboard cannot be opened or used.
#[derive(Debug)]
pub enum NativeClipboardError {
    Unavailable,
    Backend(arboard::Error),
}

impl fmt::Display for NativeClipboardError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Unavailable => formatter.write_str("native clipboard is unavailable"),
            Self::Backend(error) => write!(formatter, "native clipboard error: {error}"),
        }
    }
}

impl Error for NativeClipboardError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::Unavailable => None,
            Self::Backend(error) => Some(error),
        }
    }
}

impl From<arboard::Error> for NativeClipboardError {
    fn from(error: arboard::Error) -> Self {
        Self::Backend(error)
    }
}

#[cfg(test)]
mod tests {
    use super::{apply_key_code, apply_logical_key, clamp_coordinate, NativeInputAdapter};
    use crate::{input::InputState, TextInputEvent};
    use winit::keyboard::{KeyCode, NamedKey};

    #[test]
    fn unavailable_clipboard_is_reported_without_requiring_a_system_service() {
        let mut clipboard = super::NativeClipboard::unavailable();
        assert!(!clipboard.is_available());
        assert!(matches!(
            clipboard.resolve(&crate::ClipboardAction::Paste),
            Err(super::NativeClipboardError::Unavailable)
        ));
        assert!(matches!(
            clipboard.resolve(&crate::ClipboardAction::Copy("text".into())),
            Err(super::NativeClipboardError::Unavailable)
        ));
    }

    #[test]
    fn native_key_mapping_preserves_shortcuts_and_navigation() {
        let mut input = InputState::default();
        apply_key_code(KeyCode::ArrowLeft, true, true, &mut input);
        apply_key_code(KeyCode::Backspace, true, true, &mut input);
        apply_logical_key(
            &winit::keyboard::Key::Character("a".into()),
            true,
            &mut input,
        );
        apply_logical_key(
            &winit::keyboard::Key::Character("c".into()),
            true,
            &mut input,
        );

        assert!(input.left_pressed);
        assert!(input.backspace_pressed);
        assert!(input.select_all_pressed);
        assert!(input.copy_pressed);
        assert!(input.shift_down);
        assert!(input.control_down);

        apply_key_code(KeyCode::Space, false, false, &mut input);
        assert!(input.space_pressed);
    }

    #[test]
    fn super_modifier_enables_command_style_editing_shortcuts() {
        use winit::keyboard::ModifiersState;

        let mut adapter = NativeInputAdapter::new();
        adapter.update_modifiers(ModifiersState::SUPER);
        let modifiers = adapter.take_frame();
        assert!(modifiers.super_down);
        assert!(!modifiers.control_down);

        let mut input = InputState {
            super_down: modifiers.super_down,
            ..InputState::default()
        };
        apply_logical_key(
            &winit::keyboard::Key::Character("a".into()),
            input.super_down,
            &mut input,
        );
        apply_logical_key(
            &winit::keyboard::Key::Character("c".into()),
            input.super_down,
            &mut input,
        );
        apply_logical_key(
            &winit::keyboard::Key::Character("x".into()),
            input.super_down,
            &mut input,
        );
        apply_logical_key(
            &winit::keyboard::Key::Character("v".into()),
            input.super_down,
            &mut input,
        );
        input.control_down = modifiers.control_down;
        input.super_down = modifiers.super_down;

        assert!(input.select_all_pressed);
        assert!(input.copy_pressed);
        assert!(input.cut_pressed);
        assert!(input.paste_pressed);
        assert!(input.super_down);
        assert!(!input.control_down);
    }

    #[test]
    fn logical_backspace_is_supported_when_physical_key_is_unidentified() {
        let mut input = InputState::default();
        apply_logical_key(
            &winit::keyboard::Key::Named(NamedKey::Backspace),
            false,
            &mut input,
        );
        assert!(input.backspace_pressed);
    }

    #[test]
    fn command_shortcuts_follow_logical_keys_instead_of_us_physical_positions() {
        let mut input = InputState::default();

        apply_logical_key(
            &winit::keyboard::Key::Character("A".into()),
            true,
            &mut input,
        );
        apply_logical_key(
            &winit::keyboard::Key::Character("c".into()),
            true,
            &mut input,
        );
        apply_logical_key(
            &winit::keyboard::Key::Character("x".into()),
            true,
            &mut input,
        );
        apply_logical_key(
            &winit::keyboard::Key::Character("v".into()),
            true,
            &mut input,
        );

        assert!(input.select_all_pressed);
        assert!(input.copy_pressed);
        assert!(input.cut_pressed);
        assert!(input.paste_pressed);
    }

    #[test]
    fn logical_shortcuts_are_ignored_without_control_or_command_modifier() {
        let mut input = InputState::default();
        apply_logical_key(
            &winit::keyboard::Key::Character("a".into()),
            false,
            &mut input,
        );

        assert!(!input.select_all_pressed);
        assert!(!input.copy_pressed);
        assert!(!input.cut_pressed);
        assert!(!input.paste_pressed);
    }

    #[test]
    fn native_text_insertion_filters_control_characters_and_empty_values() {
        assert_eq!(
            super::insertable_text("hello\n\u{0007}world"),
            Some("helloworld".to_owned())
        );
        assert_eq!(super::insertable_text("\n\t\u{0000}"), None);
        assert_eq!(super::insertable_text("é漢字"), Some("é漢字".to_owned()));
    }

    #[test]
    fn named_editing_keys_are_not_forwarded_as_text() {
        assert!(!super::accepts_text(&winit::keyboard::Key::Named(
            NamedKey::Backspace
        )));
        assert!(!super::accepts_text(&winit::keyboard::Key::Named(
            NamedKey::Delete
        )));
        assert!(super::accepts_text(&winit::keyboard::Key::Named(
            NamedKey::Space
        )));
        assert!(super::accepts_text(&winit::keyboard::Key::Character(
            "a".into()
        )));
    }

    #[test]
    fn native_input_frames_clear_edges_but_preserve_modifiers_and_pointer() {
        let mut adapter = NativeInputAdapter::new();
        adapter.mouse_position = Some(crate::Point::new(12, 34));
        adapter.left_mouse_down = true;
        adapter.shift_down = true;
        adapter.super_down = true;
        adapter.frame.enter_pressed = true;

        let first = adapter.take_frame();
        assert!(first.enter_pressed);
        assert!(first.left_mouse_down);
        assert!(first.shift_down);
        assert!(first.super_down);
        assert_eq!(first.mouse_position, Some(crate::Point::new(12, 34)));

        let second = adapter.take_frame();
        assert!(!second.enter_pressed);
        assert!(second.left_mouse_down);
        assert!(second.shift_down);
        assert!(second.super_down);
    }

    #[test]
    fn ime_events_are_kept_as_composition_events() {
        let mut adapter = NativeInputAdapter::new();
        adapter
            .frame
            .text_events
            .push(TextInputEvent::CompositionUpdate("に".to_owned()));
        let frame = adapter.take_frame();
        assert_eq!(
            frame.text_events,
            vec![TextInputEvent::CompositionUpdate("に".to_owned())]
        );
    }

    #[test]
    fn native_ime_lifecycle_is_forwarded_in_order_and_resets_transient_events() {
        use winit::event::{Ime, WindowEvent};

        let mut adapter = NativeInputAdapter::new();
        adapter.process_window_event(&WindowEvent::Ime(Ime::Enabled));
        assert!(!adapter.ime_composing);

        adapter.process_window_event(&WindowEvent::Ime(Ime::Preedit("に".to_owned(), None)));
        adapter.process_window_event(&WindowEvent::Ime(Ime::Commit("日本".to_owned())));
        let frame = adapter.take_frame();
        assert_eq!(
            frame.text_events,
            vec![
                TextInputEvent::CompositionUpdate("に".to_owned()),
                TextInputEvent::CompositionCommit("日本".to_owned()),
            ]
        );

        // A committed composition leaves ordinary keyboard text enabled.
        assert!(!adapter.ime_composing);
        assert!(adapter.take_frame().text_events.is_empty());

        adapter.process_window_event(&WindowEvent::Ime(Ime::Disabled));
        assert!(!adapter.ime_composing);
        assert_eq!(
            adapter.take_frame().text_events,
            vec![TextInputEvent::CompositionCancel]
        );
    }

    #[test]
    fn enabling_ime_does_not_block_ordinary_keyboard_text() {
        use winit::event::{Ime, WindowEvent};

        let mut adapter = NativeInputAdapter::new();
        adapter.process_window_event(&WindowEvent::Ime(Ime::Enabled));

        assert!(super::should_insert_key_text(
            adapter.ime_composing,
            false,
            false,
            false,
        ));

        adapter.process_window_event(&WindowEvent::Ime(Ime::Preedit("かな".to_owned(), None)));
        assert!(!super::should_insert_key_text(
            adapter.ime_composing,
            false,
            false,
            false,
        ));

        adapter.process_window_event(&WindowEvent::Ime(Ime::Commit("仮名".to_owned())));
        assert!(super::should_insert_key_text(
            adapter.ime_composing,
            false,
            false,
            false,
        ));
    }

    #[test]
    fn focus_loss_cancels_active_ime_composition_exactly_once() {
        use winit::event::{Ime, WindowEvent};

        let mut adapter = NativeInputAdapter::new();
        adapter.process_window_event(&WindowEvent::Ime(Ime::Enabled));
        adapter.process_window_event(&WindowEvent::Ime(Ime::Preedit("かな".to_owned(), None)));
        adapter.process_window_event(&WindowEvent::Focused(false));

        let frame = adapter.take_frame();
        assert_eq!(frame.text_events, vec![TextInputEvent::CompositionCancel]);
        assert!(!adapter.ime_composing);
        assert!(adapter.take_frame().text_events.is_empty());
    }

    #[test]
    fn losing_focus_discards_stale_input_edges_and_resets_click_history() {
        use winit::event::WindowEvent;

        let mut adapter = NativeInputAdapter::new();
        adapter.mouse_position = Some(crate::Point::new(40, 60));
        adapter.left_mouse_down = true;
        adapter.right_mouse_down = true;
        adapter.frame.enter_pressed = true;
        adapter.frame.left_mouse_pressed = true;
        adapter.frame.right_mouse_pressed = true;
        adapter.frame.shortcut_keys.push('a');
        adapter
            .frame
            .text_events
            .push(TextInputEvent::Insert("x".into()));
        assert_eq!(
            adapter
                .left_click_tracker
                .record(Some(crate::Point::new(4, 4))),
            1
        );

        adapter.process_window_event(&WindowEvent::Focused(false));
        let frame = adapter.take_frame();

        assert!(!frame.enter_pressed);
        assert!(!frame.left_mouse_pressed);
        assert!(!frame.right_mouse_pressed);
        assert!(frame.left_mouse_released);
        assert!(frame.shortcut_keys.is_empty());
        assert_eq!(frame.text_events, vec![TextInputEvent::CompositionCancel]);
        assert!(!frame.left_mouse_down);
        assert!(!frame.right_mouse_down);
        assert_eq!(frame.mouse_position, None);
        assert_eq!(
            adapter
                .left_click_tracker
                .record(Some(crate::Point::new(4, 4))),
            1
        );
    }

    #[test]
    fn losing_focus_resets_modifiers_mouse_buttons_and_ime_state() {
        use winit::event::WindowEvent;
        use winit::keyboard::ModifiersState;

        let mut adapter = NativeInputAdapter::new();
        adapter.update_modifiers(
            ModifiersState::SHIFT
                | ModifiersState::CONTROL
                | ModifiersState::SUPER
                | ModifiersState::ALT,
        );
        adapter.left_mouse_down = true;
        adapter.right_mouse_down = true;
        adapter.ime_composing = true;

        adapter.process_window_event(&WindowEvent::Focused(false));

        let frame = adapter.take_frame();
        assert!(!frame.shift_down);
        assert!(!frame.control_down);
        assert!(!frame.super_down);
        assert!(!frame.alt_down);
        assert!(!frame.left_mouse_down);
        assert!(!frame.right_mouse_down);
        assert!(frame.left_mouse_released);
        assert!(!adapter.ime_composing);
        assert!(frame
            .text_events
            .contains(&TextInputEvent::CompositionCancel));
    }

    #[test]
    fn native_pointer_events_update_position_and_button_edges() {
        use winit::{
            dpi::PhysicalPosition,
            event::DeviceId,
            event::{ElementState, MouseButton, WindowEvent},
        };

        let mut adapter = NativeInputAdapter::new();
        let device_id = DeviceId::dummy();
        adapter.process_window_event(&WindowEvent::CursorMoved {
            device_id,
            position: PhysicalPosition::new(123.0, 45.0),
        });
        adapter.process_window_event(&WindowEvent::MouseInput {
            device_id,
            state: ElementState::Pressed,
            button: MouseButton::Left,
        });
        adapter.process_window_event(&WindowEvent::MouseInput {
            device_id,
            state: ElementState::Pressed,
            button: MouseButton::Right,
        });

        let pressed = adapter.take_frame();
        assert_eq!(pressed.mouse_position, Some(crate::Point::new(123, 45)));
        assert!(pressed.left_mouse_down);
        assert!(pressed.left_mouse_pressed);
        assert!(pressed.right_mouse_down);
        assert!(pressed.right_mouse_pressed);

        adapter.process_window_event(&WindowEvent::MouseInput {
            device_id,
            state: ElementState::Released,
            button: MouseButton::Left,
        });
        adapter.process_window_event(&WindowEvent::CursorLeft { device_id });
        let released = adapter.take_frame();
        assert_eq!(released.mouse_position, None);
        assert!(!released.left_mouse_down);
        assert!(released.left_mouse_released);
        assert!(released.right_mouse_down);
        assert!(!released.left_mouse_pressed);
        assert!(!released.right_mouse_pressed);
    }

    #[test]
    fn native_wheel_events_accumulate_until_the_next_input_frame() {
        use winit::{
            dpi::PhysicalPosition,
            event::{DeviceId, MouseScrollDelta, WindowEvent},
        };

        let mut adapter = NativeInputAdapter::new();
        let device_id = DeviceId::dummy();
        adapter.process_window_event(&WindowEvent::MouseWheel {
            device_id,
            delta: MouseScrollDelta::LineDelta(1.0, 1.0),
            phase: winit::event::TouchPhase::Moved,
        });
        adapter.process_window_event(&WindowEvent::MouseWheel {
            device_id,
            delta: MouseScrollDelta::PixelDelta(PhysicalPosition::new(12.0, 12.0)),
            phase: winit::event::TouchPhase::Moved,
        });

        let frame = adapter.take_frame();
        assert_eq!(frame.scroll_delta_x, -60);
        assert_eq!(frame.scroll_delta_y, -60);
        let next_frame = adapter.take_frame();
        assert_eq!(next_frame.scroll_delta_x, 0);
        assert_eq!(next_frame.scroll_delta_y, 0);
    }

    #[test]
    fn horizontal_wheel_line_and_pixel_deltas_use_consistent_scroll_direction() {
        use super::scroll_delta_x_to_pixels;
        use winit::dpi::PhysicalPosition;
        use winit::event::MouseScrollDelta;

        assert_eq!(
            scroll_delta_x_to_pixels(&MouseScrollDelta::LineDelta(1.0, 0.0)),
            -48
        );
        assert_eq!(
            scroll_delta_x_to_pixels(&MouseScrollDelta::LineDelta(-2.0, 0.0)),
            96
        );
        assert_eq!(
            scroll_delta_x_to_pixels(&MouseScrollDelta::PixelDelta(PhysicalPosition::new(
                17.0, 0.0
            ))),
            -17
        );
        assert_eq!(
            scroll_delta_x_to_pixels(&MouseScrollDelta::PixelDelta(PhysicalPosition::new(
                -9.0, 0.0
            ))),
            9
        );
    }

    #[test]
    fn wheel_line_and_pixel_deltas_use_consistent_scroll_direction() {
        use super::scroll_delta_to_pixels;
        use winit::dpi::PhysicalPosition;
        use winit::event::MouseScrollDelta;

        assert_eq!(
            scroll_delta_to_pixels(&MouseScrollDelta::LineDelta(0.0, 1.0)),
            -48
        );
        assert_eq!(
            scroll_delta_to_pixels(&MouseScrollDelta::LineDelta(0.0, -2.0)),
            96
        );
        assert_eq!(
            scroll_delta_to_pixels(&MouseScrollDelta::PixelDelta(PhysicalPosition::new(
                0.0, 17.0
            ))),
            -17
        );
        assert_eq!(
            scroll_delta_to_pixels(&MouseScrollDelta::PixelDelta(PhysicalPosition::new(
                0.0, -9.0
            ))),
            9
        );
    }

    #[test]
    fn wheel_delta_conversion_handles_non_finite_and_extreme_values() {
        use super::scroll_delta_to_pixels;
        use winit::dpi::PhysicalPosition;
        use winit::event::MouseScrollDelta;

        assert_eq!(
            scroll_delta_to_pixels(&MouseScrollDelta::PixelDelta(PhysicalPosition::new(
                0.0,
                f64::NAN
            ))),
            0
        );
        assert_eq!(
            scroll_delta_to_pixels(&MouseScrollDelta::PixelDelta(PhysicalPosition::new(
                0.0,
                f64::INFINITY
            ))),
            0
        );
    }

    #[test]
    fn native_pointer_coordinates_are_clamped_and_non_finite_values_are_safe() {
        assert_eq!(clamp_coordinate(42.4), 42);
        assert_eq!(clamp_coordinate(f64::INFINITY), 0);
        assert_eq!(clamp_coordinate(f64::NAN), 0);
        assert_eq!(clamp_coordinate(f64::MAX), i32::MAX);
    }

    #[test]
    fn losing_focus_discards_accumulated_horizontal_and_vertical_wheel_deltas() {
        use winit::{
            dpi::PhysicalPosition,
            event::{DeviceId, MouseScrollDelta, WindowEvent},
        };

        let mut adapter = NativeInputAdapter::new();
        let device_id = DeviceId::dummy();
        adapter.process_window_event(&WindowEvent::MouseWheel {
            device_id,
            delta: MouseScrollDelta::PixelDelta(PhysicalPosition::new(24.0, -36.0)),
            phase: winit::event::TouchPhase::Moved,
        });
        assert_eq!(adapter.frame.scroll_delta_x, -24);
        assert_eq!(adapter.frame.scroll_delta_y, 36);

        adapter.process_window_event(&WindowEvent::Focused(false));
        let frame = adapter.take_frame();

        assert_eq!(frame.scroll_delta_x, 0);
        assert_eq!(frame.scroll_delta_y, 0);
    }
}
