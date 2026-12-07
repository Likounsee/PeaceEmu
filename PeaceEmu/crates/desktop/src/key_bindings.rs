//! User-configurable desktop keyboard bindings.

#[cfg(test)]
use emulation_core::core_io::InputControl;
use std::{fs, path::Path};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum Key {
    ArrowUp,
    ArrowDown,
    ArrowLeft,
    ArrowRight,
    Escape,
    Tab,
    Backspace,
    Enter,
    Space,
    Insert,
    Delete,
    Home,
    End,
    PageUp,
    PageDown,
    Copy,
    Cut,
    Paste,
    Colon,
    Semicolon,
    Comma,
    Minus,
    Period,
    Plus,
    Equals,
    Slash,
    Questionmark,
    Backslash,
    Pipe,
    OpenBracket,
    CloseBracket,
    Backtick,
    Num0,
    Num1,
    Num2,
    Num3,
    Num4,
    Num5,
    Num6,
    Num7,
    Num8,
    Num9,
    A,
    B,
    C,
    D,
    E,
    F,
    G,
    H,
    I,
    J,
    K,
    L,
    M,
    N,
    O,
    P,
    Q,
    R,
    S,
    T,
    U,
    V,
    W,
    X,
    Y,
    Z,
    F1,
    F2,
    F3,
    F4,
    F5,
    F6,
    F7,
    F8,
    F9,
    F10,
    F11,
    F12,
    F13,
    F14,
    F15,
    F16,
    F17,
    F18,
    F19,
    F20,
    F21,
    F22,
    F23,
    F24,
    F25,
    F26,
    F27,
    F28,
    F29,
    F30,
    F31,
    F32,
    F33,
    F34,
    F35,
}
impl Key {
    pub(crate) fn from_name(name: &str) -> Option<Self> {
        match name.trim().to_ascii_lowercase().as_str() {
            "arrowup" => Some(Self::ArrowUp),
            "arrowdown" => Some(Self::ArrowDown),
            "arrowleft" => Some(Self::ArrowLeft),
            "arrowright" => Some(Self::ArrowRight),
            "escape" => Some(Self::Escape),
            "tab" => Some(Self::Tab),
            "backspace" => Some(Self::Backspace),
            "enter" => Some(Self::Enter),
            "space" => Some(Self::Space),
            "insert" => Some(Self::Insert),
            "delete" => Some(Self::Delete),
            "home" => Some(Self::Home),
            "end" => Some(Self::End),
            "pageup" => Some(Self::PageUp),
            "pagedown" => Some(Self::PageDown),
            "copy" => Some(Self::Copy),
            "cut" => Some(Self::Cut),
            "paste" => Some(Self::Paste),
            "colon" => Some(Self::Colon),
            "semicolon" => Some(Self::Semicolon),
            "comma" => Some(Self::Comma),
            "minus" => Some(Self::Minus),
            "period" => Some(Self::Period),
            "plus" => Some(Self::Plus),
            "equals" => Some(Self::Equals),
            "slash" => Some(Self::Slash),
            "questionmark" => Some(Self::Questionmark),
            "backslash" => Some(Self::Backslash),
            "pipe" => Some(Self::Pipe),
            "openbracket" => Some(Self::OpenBracket),
            "closebracket" => Some(Self::CloseBracket),
            "backtick" => Some(Self::Backtick),
            "num0" => Some(Self::Num0),
            "num1" => Some(Self::Num1),
            "num2" => Some(Self::Num2),
            "num3" => Some(Self::Num3),
            "num4" => Some(Self::Num4),
            "num5" => Some(Self::Num5),
            "num6" => Some(Self::Num6),
            "num7" => Some(Self::Num7),
            "num8" => Some(Self::Num8),
            "num9" => Some(Self::Num9),
            "a" => Some(Self::A),
            "b" => Some(Self::B),
            "c" => Some(Self::C),
            "d" => Some(Self::D),
            "e" => Some(Self::E),
            "f" => Some(Self::F),
            "g" => Some(Self::G),
            "h" => Some(Self::H),
            "i" => Some(Self::I),
            "j" => Some(Self::J),
            "k" => Some(Self::K),
            "l" => Some(Self::L),
            "m" => Some(Self::M),
            "n" => Some(Self::N),
            "o" => Some(Self::O),
            "p" => Some(Self::P),
            "q" => Some(Self::Q),
            "r" => Some(Self::R),
            "s" => Some(Self::S),
            "t" => Some(Self::T),
            "u" => Some(Self::U),
            "v" => Some(Self::V),
            "w" => Some(Self::W),
            "x" => Some(Self::X),
            "y" => Some(Self::Y),
            "z" => Some(Self::Z),
            "f1" => Some(Self::F1),
            "f2" => Some(Self::F2),
            "f3" => Some(Self::F3),
            "f4" => Some(Self::F4),
            "f5" => Some(Self::F5),
            "f6" => Some(Self::F6),
            "f7" => Some(Self::F7),
            "f8" => Some(Self::F8),
            "f9" => Some(Self::F9),
            "f10" => Some(Self::F10),
            "f11" => Some(Self::F11),
            "f12" => Some(Self::F12),
            "f13" => Some(Self::F13),
            "f14" => Some(Self::F14),
            "f15" => Some(Self::F15),
            "f16" => Some(Self::F16),
            "f17" => Some(Self::F17),
            "f18" => Some(Self::F18),
            "f19" => Some(Self::F19),
            "f20" => Some(Self::F20),
            "f21" => Some(Self::F21),
            "f22" => Some(Self::F22),
            "f23" => Some(Self::F23),
            "f24" => Some(Self::F24),
            "f25" => Some(Self::F25),
            "f26" => Some(Self::F26),
            "f27" => Some(Self::F27),
            "f28" => Some(Self::F28),
            "f29" => Some(Self::F29),
            "f30" => Some(Self::F30),
            "f31" => Some(Self::F31),
            "f32" => Some(Self::F32),
            "f33" => Some(Self::F33),
            "f34" => Some(Self::F34),
            "f35" => Some(Self::F35),
            _ => None,
        }
    }
    pub(crate) const fn name(self) -> &'static str {
        match self {
            Self::ArrowUp => "ArrowUp",
            Self::ArrowDown => "ArrowDown",
            Self::ArrowLeft => "ArrowLeft",
            Self::ArrowRight => "ArrowRight",
            Self::Escape => "Escape",
            Self::Tab => "Tab",
            Self::Backspace => "Backspace",
            Self::Enter => "Enter",
            Self::Space => "Space",
            Self::Insert => "Insert",
            Self::Delete => "Delete",
            Self::Home => "Home",
            Self::End => "End",
            Self::PageUp => "PageUp",
            Self::PageDown => "PageDown",
            Self::Copy => "Copy",
            Self::Cut => "Cut",
            Self::Paste => "Paste",
            Self::Colon => "Colon",
            Self::Semicolon => "Semicolon",
            Self::Comma => "Comma",
            Self::Minus => "Minus",
            Self::Period => "Period",
            Self::Plus => "Plus",
            Self::Equals => "Equals",
            Self::Slash => "Slash",
            Self::Questionmark => "Questionmark",
            Self::Backslash => "Backslash",
            Self::Pipe => "Pipe",
            Self::OpenBracket => "OpenBracket",
            Self::CloseBracket => "CloseBracket",
            Self::Backtick => "Backtick",
            Self::Num0 => "Num0",
            Self::Num1 => "Num1",
            Self::Num2 => "Num2",
            Self::Num3 => "Num3",
            Self::Num4 => "Num4",
            Self::Num5 => "Num5",
            Self::Num6 => "Num6",
            Self::Num7 => "Num7",
            Self::Num8 => "Num8",
            Self::Num9 => "Num9",
            Self::A => "A",
            Self::B => "B",
            Self::C => "C",
            Self::D => "D",
            Self::E => "E",
            Self::F => "F",
            Self::G => "G",
            Self::H => "H",
            Self::I => "I",
            Self::J => "J",
            Self::K => "K",
            Self::L => "L",
            Self::M => "M",
            Self::N => "N",
            Self::O => "O",
            Self::P => "P",
            Self::Q => "Q",
            Self::R => "R",
            Self::S => "S",
            Self::T => "T",
            Self::U => "U",
            Self::V => "V",
            Self::W => "W",
            Self::X => "X",
            Self::Y => "Y",
            Self::Z => "Z",
            Self::F1 => "F1",
            Self::F2 => "F2",
            Self::F3 => "F3",
            Self::F4 => "F4",
            Self::F5 => "F5",
            Self::F6 => "F6",
            Self::F7 => "F7",
            Self::F8 => "F8",
            Self::F9 => "F9",
            Self::F10 => "F10",
            Self::F11 => "F11",
            Self::F12 => "F12",
            Self::F13 => "F13",
            Self::F14 => "F14",
            Self::F15 => "F15",
            Self::F16 => "F16",
            Self::F17 => "F17",
            Self::F18 => "F18",
            Self::F19 => "F19",
            Self::F20 => "F20",
            Self::F21 => "F21",
            Self::F22 => "F22",
            Self::F23 => "F23",
            Self::F24 => "F24",
            Self::F25 => "F25",
            Self::F26 => "F26",
            Self::F27 => "F27",
            Self::F28 => "F28",
            Self::F29 => "F29",
            Self::F30 => "F30",
            Self::F31 => "F31",
            Self::F32 => "F32",
            Self::F33 => "F33",
            Self::F34 => "F34",
            Self::F35 => "F35",
        }
    }
}

pub(crate) const ACTIONS: [(&str, &str); 10] = [
    ("Haut", "Up"),
    ("Bas", "Down"),
    ("Gauche", "Left"),
    ("Droite", "Right"),
    ("A", "Action1"),
    ("B", "Action2"),
    ("X", "Action3"),
    ("Y", "Action4"),
    ("Start", "Start"),
    ("Select", "Select"),
];

const DEFAULTS: [Key; 10] = [
    Key::ArrowUp,
    Key::ArrowDown,
    Key::ArrowLeft,
    Key::ArrowRight,
    Key::Z,
    Key::X,
    Key::A,
    Key::S,
    Key::Enter,
    // Space is handled as a normal key event by the GhostEngine viewport.
    Key::Space,
];

const LEGACY_DEFAULTS: [Key; 10] = [
    Key::ArrowUp,
    Key::ArrowDown,
    Key::ArrowLeft,
    Key::ArrowRight,
    Key::Z,
    Key::X,
    Key::A,
    Key::S,
    Key::Enter,
    Key::Backspace,
];

pub(crate) struct KeyBindings {
    keys: [Key; 10],
}

impl KeyBindings {
    pub(crate) fn load(config: Option<&Path>, module_id: &str) -> Self {
        Self::load_inner(config, module_id, true)
    }

    /// Loads only this module's file; never inherits another module's legacy
    /// global bindings. Use this for newly introduced, isolated controller maps.
    pub(crate) fn load_isolated(config: Option<&Path>, module_id: &str) -> Self {
        Self::load_inner(config, module_id, false)
    }

    fn load_inner(config: Option<&Path>, module_id: &str, inherit_legacy: bool) -> Self {
        let mut bindings = Self { keys: DEFAULTS };
        let Some(directory) = config.and_then(Path::parent) else {
            return bindings;
        };
        if !valid_module_id(module_id) {
            return bindings;
        }
        let module_path = directory
            .join("keybindings")
            .join(format!("{module_id}.conf"));
        let contents = read_binding_file(&module_path).or_else(|| {
            inherit_legacy
                .then(|| read_binding_file(&directory.join("keybindings.conf")))
                .flatten()
        });
        let Some(contents) = contents else {
            return bindings;
        };
        for line in contents.lines() {
            let Some((index, value)) = line.split_once('=') else {
                continue;
            };
            let Ok(index) = index.parse::<usize>() else {
                continue;
            };
            if index >= bindings.keys.len() {
                continue;
            }
            let Some(key) = parse_key(value) else {
                continue;
            };
            let virtual_key = windows_virtual_key(key);
            let duplicate = bindings.keys.iter().enumerate().any(|(other, existing)| {
                other != index && windows_virtual_key(*existing) == virtual_key
            });
            if !duplicate {
                bindings.keys[index] = key;
            }
        }
        // Upgrade files saved with the previous built-in defaults, without
        // overwriting a user's intentionally customized Select binding.
        if bindings.keys == LEGACY_DEFAULTS {
            bindings.keys = DEFAULTS;
        }
        bindings
    }

    pub(crate) fn set(&mut self, index: usize, key: Key) -> Result<(), usize> {
        if index >= self.keys.len() {
            return Err(index);
        }
        if windows_virtual_key(key) == 0 {
            return Err(usize::MAX);
        }
        let virtual_key = windows_virtual_key(key);
        if let Some(other) = self
            .keys
            .iter()
            .position(|existing| windows_virtual_key(*existing) == virtual_key)
        {
            if other != index {
                return Err(other);
            }
        }
        self.keys[index] = key;
        Ok(())
    }

    /// Assigns `key` to the action at `index`. When another action already
    /// uses that key, the two actions swap keys instead of refusing.
    ///
    /// Returns the other action when a swap happened. The error value is the
    /// same as [`KeyBindings::set`]: `usize::MAX` for an unsupported key.
    pub(crate) fn assign_or_swap(
        &mut self,
        index: usize,
        key: Key,
    ) -> Result<Option<usize>, usize> {
        match self.set(index, key) {
            Ok(()) => Ok(None),
            Err(other) if other < self.keys.len() => {
                self.keys.swap(index, other);
                Ok(Some(other))
            }
            Err(error) => Err(error),
        }
    }

    /// Windows virtual-key codes in the NES module's A, B, Select, Start, Up, Down, Left, Right order.
    pub(crate) fn nes_virtual_key_codes(&self) -> [i32; 8] {
        [4, 5, 9, 8, 0, 1, 2, 3].map(|index| windows_virtual_key(self.keys[index]))
    }

    /// Windows virtual-key codes in the GBA hardware order: A, B, Select,
    /// Start, Right, Left, Up, Down, R, L.
    pub(crate) fn gba_virtual_key_codes(&self) -> [i32; 10] {
        [4, 5, 9, 8, 3, 2, 0, 1, 7, 6].map(|index| windows_virtual_key(self.keys[index]))
    }

    #[cfg(test)]
    pub(crate) fn control(&self, key: Key) -> Option<InputControl> {
        self.keys
            .iter()
            .position(|candidate| *candidate == key)
            .map(|index| match index {
                0 => InputControl::Up,
                1 => InputControl::Down,
                2 => InputControl::Left,
                3 => InputControl::Right,
                4 => InputControl::Action1,
                5 => InputControl::Action2,
                6 => InputControl::Action3,
                7 => InputControl::Action4,
                8 => InputControl::Start,
                _ => InputControl::Select,
            })
    }

    pub(crate) fn reset(&mut self) {
        self.keys = DEFAULTS;
    }

    pub(crate) fn label(&self, index: usize) -> String {
        key_name(self.keys[index]).to_owned()
    }

    /// Human-readable key name for the settings page: arrows as symbols and
    /// translated names for the common special keys.
    pub(crate) fn display_label(&self, index: usize, french: bool) -> String {
        match self.keys[index] {
            Key::ArrowUp => "↑".to_owned(),
            Key::ArrowDown => "↓".to_owned(),
            Key::ArrowLeft => "←".to_owned(),
            Key::ArrowRight => "→".to_owned(),
            Key::Enter if french => "Entrée".to_owned(),
            Key::Backspace if french => "Retour arrière".to_owned(),
            Key::Space if french => "Espace".to_owned(),
            Key::Escape if french => "Échap".to_owned(),
            Key::F25 if french => "Ctrl".to_owned(),
            Key::F26 if french => "Alt".to_owned(),
            Key::F27 if french => "Maj".to_owned(),
            Key::F28 if french => "Windows".to_owned(),
            _ => self.label(index),
        }
    }

    pub(crate) fn save(&self, config: Option<&Path>, module_id: &str) -> std::io::Result<()> {
        let directory = config.and_then(Path::parent).ok_or_else(|| {
            std::io::Error::new(
                std::io::ErrorKind::NotFound,
                "configuration directory unavailable",
            )
        })?;
        if !valid_module_id(module_id) {
            return Err(std::io::Error::new(
                std::io::ErrorKind::InvalidInput,
                "invalid module identifier",
            ));
        }
        let directory = directory.join("keybindings");
        fs::create_dir_all(&directory)?;
        let mut contents = String::from("# PeaceEmu module keyboard bindings v1\n");
        for (index, key) in self.keys.iter().enumerate() {
            contents.push_str(&format!("{index}={}\n", key_name(*key)));
        }
        // Write to a temporary file first so a crash cannot leave a truncated
        // mapping behind.
        let target = directory.join(format!("{module_id}.conf"));
        let temporary = directory.join(format!("{module_id}.conf.tmp"));
        fs::write(&temporary, contents)?;
        fs::rename(&temporary, &target)
    }
}

fn valid_module_id(module_id: &str) -> bool {
    !module_id.is_empty()
        && module_id
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || byte == b'-' || byte == b'_')
}

fn read_binding_file(path: &Path) -> Option<String> {
    let metadata = fs::symlink_metadata(path).ok()?;
    if !metadata.file_type().is_file() || metadata.len() > 4096 {
        return None;
    }
    fs::read_to_string(path).ok()
}

fn windows_virtual_key(key: Key) -> i32 {
    match key {
        Key::ArrowUp => 0x26,
        Key::ArrowDown => 0x28,
        Key::ArrowLeft => 0x25,
        Key::ArrowRight => 0x27,
        Key::Escape => 0x1B,
        Key::Tab => 0x09,
        Key::Backspace => 0x08,
        Key::Enter => 0x0D,
        Key::Space => 0x20,
        Key::Insert => 0x2D,
        Key::Delete => 0x2E,
        Key::Home => 0x24,
        Key::End => 0x23,
        Key::PageUp => 0x21,
        Key::PageDown => 0x22,
        Key::Copy => 0xE2,
        Key::Cut => 0xE3,
        Key::Paste => 0xE4,
        Key::Colon | Key::Semicolon => 0xBA,
        Key::Comma => 0xBC,
        Key::Minus => 0xBD,
        Key::Period => 0xBE,
        Key::Plus | Key::Equals => 0xBB,
        Key::Slash | Key::Questionmark => 0xBF,
        Key::Backslash | Key::Pipe => 0xDC,
        Key::OpenBracket => 0xDB,
        Key::CloseBracket => 0xDD,
        Key::Backtick => 0xC0,
        Key::Num0 => 0x30,
        Key::Num1 => 0x31,
        Key::Num2 => 0x32,
        Key::Num3 => 0x33,
        Key::Num4 => 0x34,
        Key::Num5 => 0x35,
        Key::Num6 => 0x36,
        Key::Num7 => 0x37,
        Key::Num8 => 0x38,
        Key::Num9 => 0x39,
        Key::A => 0x41,
        Key::B => 0x42,
        Key::C => 0x43,
        Key::D => 0x44,
        Key::E => 0x45,
        Key::F => 0x46,
        Key::G => 0x47,
        Key::H => 0x48,
        Key::I => 0x49,
        Key::J => 0x4A,
        Key::K => 0x4B,
        Key::L => 0x4C,
        Key::M => 0x4D,
        Key::N => 0x4E,
        Key::O => 0x4F,
        Key::P => 0x50,
        Key::Q => 0x51,
        Key::R => 0x52,
        Key::S => 0x53,
        Key::T => 0x54,
        Key::U => 0x55,
        Key::V => 0x56,
        Key::W => 0x57,
        Key::X => 0x58,
        Key::Y => 0x59,
        Key::Z => 0x5A,
        Key::F1 => 0x70,
        Key::F2 => 0x71,
        Key::F3 => 0x72,
        Key::F4 => 0x73,
        Key::F5 => 0x74,
        Key::F6 => 0x75,
        Key::F7 => 0x76,
        Key::F8 => 0x77,
        Key::F9 => 0x78,
        Key::F10 => 0x79,
        Key::F11 => 0x7A,
        Key::F12 => 0x7B,
        Key::F13 => 0x7C,
        Key::F14 => 0x7D,
        Key::F15 => 0x7E,
        Key::F16 => 0x7F,
        Key::F17 => 0x80,
        Key::F18 => 0x81,
        Key::F19 => 0x82,
        Key::F20 => 0x83,
        Key::F21 => 0x84,
        Key::F22 => 0x85,
        Key::F23 => 0x86,
        Key::F24 => 0x87,
        // Reserved egui key slots represent standalone modifier keys.
        Key::F25 => 0x11, // VK_CONTROL
        Key::F26 => 0x12, // VK_MENU (Alt)
        Key::F27 => 0x10, // VK_SHIFT
        Key::F28 => 0x5B, // VK_LWIN
        Key::F29 | Key::F30 | Key::F31 | Key::F32 | Key::F33 | Key::F34 | Key::F35 => 0,
    }
}

fn key_name(key: Key) -> &'static str {
    match key {
        Key::F25 => "Ctrl",
        Key::F26 => "Alt",
        Key::F27 => "Shift",
        Key::F28 => "Super",
        _ => key.name(),
    }
}

fn parse_key(value: &str) -> Option<Key> {
    match value.trim().to_ascii_lowercase().as_str() {
        "ctrl" | "control" => Some(Key::F25),
        "alt" => Some(Key::F26),
        "shift" => Some(Key::F27),
        "super" | "windows" | "win" | "meta" => Some(Key::F28),
        _ => Key::from_name(value),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nes_virtual_key_codes_follow_the_child_module_order() {
        let mut bindings = KeyBindings { keys: DEFAULTS };
        assert_eq!(
            bindings.nes_virtual_key_codes(),
            [0x5A, 0x58, 0x20, 0x0D, 0x26, 0x28, 0x25, 0x27]
        );
        bindings.set(4, Key::Q).unwrap();
        assert_eq!(bindings.nes_virtual_key_codes()[0], 0x51);
    }

    #[test]
    fn gba_virtual_key_codes_follow_the_hardware_key_order() {
        let bindings = KeyBindings { keys: DEFAULTS };
        assert_eq!(
            bindings.gba_virtual_key_codes(),
            [0x5a, 0x58, 0x20, 0x0d, 0x27, 0x25, 0x26, 0x28, 0x53, 0x41]
        );
    }

    #[test]
    fn defaults_keep_existing_layout() {
        let bindings = KeyBindings { keys: DEFAULTS };
        assert_eq!(bindings.control(Key::ArrowUp), Some(InputControl::Up));
        assert_eq!(bindings.control(Key::Z), Some(InputControl::Action1));
        assert_eq!(bindings.control(Key::Space), Some(InputControl::Select));
    }

    #[test]
    fn previously_saved_default_select_binding_is_migrated_to_space() {
        let root =
            std::env::temp_dir().join(format!("peaceemu-legacy-bindings-{}", std::process::id()));
        let config = root.join("preferences.json");
        let directory = root.join("keybindings");
        std::fs::create_dir_all(&directory).unwrap();
        std::fs::write(
            directory.join("nes.conf"),
            "# PeaceEmu module keyboard bindings v1\n0=ArrowUp\n1=ArrowDown\n2=ArrowLeft\n3=ArrowRight\n4=Z\n5=X\n6=A\n7=S\n8=Enter\n9=Backspace\n",
        )
        .unwrap();

        let loaded = KeyBindings::load(Some(&config), "nes");
        assert_eq!(loaded.control(Key::Space), Some(InputControl::Select));
        assert_eq!(loaded.control(Key::Backspace), None);

        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn isolated_module_bindings_do_not_inherit_legacy_global_keys() {
        let root =
            std::env::temp_dir().join(format!("peaceemu-isolated-bindings-{}", std::process::id()));
        let config = root.join("preferences.json");
        std::fs::create_dir_all(&root).unwrap();
        std::fs::write(root.join("keybindings.conf"), "4=Q\n").unwrap();

        let inherited = KeyBindings::load(Some(&config), "nes");
        let isolated = KeyBindings::load_isolated(Some(&config), "gba");
        assert_eq!(inherited.control(Key::Q), Some(InputControl::Action1));
        assert_eq!(isolated.control(Key::Z), Some(InputControl::Action1));
        assert_eq!(isolated.control(Key::Q), None);

        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn duplicate_key_is_rejected() {
        let mut bindings = KeyBindings { keys: DEFAULTS };
        assert_eq!(bindings.set(4, Key::ArrowUp), Err(0));
        assert_eq!(bindings.control(Key::Z), Some(InputControl::Action1));
    }

    #[test]
    fn duplicate_key_is_swapped_by_assign_or_swap() {
        let mut bindings = KeyBindings { keys: DEFAULTS };
        assert_eq!(bindings.assign_or_swap(4, Key::ArrowUp), Ok(Some(0)));
        assert_eq!(bindings.control(Key::ArrowUp), Some(InputControl::Action1));
        assert_eq!(bindings.control(Key::Z), Some(InputControl::Up));
    }

    #[test]
    fn assigns_function_and_extended_egui_keys() {
        let mut bindings = KeyBindings { keys: DEFAULTS };
        bindings.assign_or_swap(4, Key::F13).unwrap();
        assert_eq!(windows_virtual_key(bindings.keys[4]), 0x7C);
        assert_eq!(bindings.label(4), "F13");
        assert_eq!(parse_key("F24"), Some(Key::F24));
        assert_eq!(parse_key("Questionmark"), Some(Key::Questionmark));
        assert_eq!(windows_virtual_key(Key::F25), 0x11);
        assert_eq!(windows_virtual_key(Key::F26), 0x12);
        assert_eq!(windows_virtual_key(Key::F27), 0x10);
        assert_eq!(windows_virtual_key(Key::F28), 0x5B);
        assert_eq!(parse_key("Ctrl"), Some(Key::F25));
        assert_eq!(parse_key("Alt"), Some(Key::F26));
        assert_eq!(parse_key("Shift"), Some(Key::F27));
        assert_eq!(parse_key("Windows"), Some(Key::F28));
        assert_eq!(windows_virtual_key(Key::F35), 0);
    }

    #[test]
    fn reassignment_changes_runtime_mapping() {
        let mut bindings = KeyBindings { keys: DEFAULTS };
        bindings.set(4, Key::Q).unwrap();
        assert_eq!(bindings.control(Key::Q), Some(InputControl::Action1));
        assert_eq!(bindings.control(Key::Z), None);
    }

    #[test]
    fn module_identifiers_reject_path_traversal() {
        assert!(valid_module_id("game-boy"));
        assert!(!valid_module_id("../nes"));
        assert!(!valid_module_id(""));
    }

    #[test]
    fn module_binding_files_are_isolated() {
        let root = std::env::temp_dir().join(format!("peaceemu-bindings-{}", std::process::id()));
        let config = root.join("preferences.json");
        let mut nes = KeyBindings { keys: DEFAULTS };
        nes.set(4, Key::Q).unwrap();
        nes.save(Some(&config), "nes").unwrap();
        let loaded_nes = KeyBindings::load(Some(&config), "nes");
        let loaded_gb = KeyBindings::load(Some(&config), "game-boy");
        assert_eq!(loaded_nes.control(Key::Q), Some(InputControl::Action1));
        assert_eq!(loaded_gb.control(Key::Z), Some(InputControl::Action1));
        std::fs::remove_dir_all(root).unwrap();
    }
}
