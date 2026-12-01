//! User-configurable desktop keyboard bindings.

use emulation_core::core_io::InputControl;
use std::{fs, path::Path};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) struct Key(&'static str);
#[allow(non_upper_case_globals)]
impl Key {
    pub const ArrowUp: Self = Self("ArrowUp");
    pub const ArrowDown: Self = Self("ArrowDown");
    pub const ArrowLeft: Self = Self("ArrowLeft");
    pub const ArrowRight: Self = Self("ArrowRight");
    pub const Escape: Self = Self("Escape");
    pub const Tab: Self = Self("Tab");
    pub const Backspace: Self = Self("Backspace");
    pub const Enter: Self = Self("Enter");
    pub const Space: Self = Self("Space");
    pub const Insert: Self = Self("Insert");
    pub const Delete: Self = Self("Delete");
    pub const Home: Self = Self("Home");
    pub const End: Self = Self("End");
    pub const PageUp: Self = Self("PageUp");
    pub const PageDown: Self = Self("PageDown");
    pub const Copy: Self = Self("Copy");
    pub const Cut: Self = Self("Cut");
    pub const Paste: Self = Self("Paste");
    pub const Colon: Self = Self("Colon");
    pub const Semicolon: Self = Self("Semicolon");
    pub const Comma: Self = Self("Comma");
    pub const Minus: Self = Self("Minus");
    pub const Period: Self = Self("Period");
    pub const Plus: Self = Self("Plus");
    pub const Equals: Self = Self("Equals");
    pub const Slash: Self = Self("Slash");
    pub const Questionmark: Self = Self("Questionmark");
    pub const Backslash: Self = Self("Backslash");
    pub const Pipe: Self = Self("Pipe");
    pub const OpenBracket: Self = Self("OpenBracket");
    pub const CloseBracket: Self = Self("CloseBracket");
    pub const Backtick: Self = Self("Backtick");
    pub const Num0: Self = Self("Num0");
    pub const Num1: Self = Self("Num1");
    pub const Num2: Self = Self("Num2");
    pub const Num3: Self = Self("Num3");
    pub const Num4: Self = Self("Num4");
    pub const Num5: Self = Self("Num5");
    pub const Num6: Self = Self("Num6");
    pub const Num7: Self = Self("Num7");
    pub const Num8: Self = Self("Num8");
    pub const Num9: Self = Self("Num9");
    pub const A: Self = Self("A");
    pub const B: Self = Self("B");
    pub const C: Self = Self("C");
    pub const D: Self = Self("D");
    pub const E: Self = Self("E");
    pub const F: Self = Self("F");
    pub const G: Self = Self("G");
    pub const H: Self = Self("H");
    pub const I: Self = Self("I");
    pub const J: Self = Self("J");
    pub const K: Self = Self("K");
    pub const L: Self = Self("L");
    pub const M: Self = Self("M");
    pub const N: Self = Self("N");
    pub const O: Self = Self("O");
    pub const P: Self = Self("P");
    pub const Q: Self = Self("Q");
    pub const R: Self = Self("R");
    pub const S: Self = Self("S");
    pub const T: Self = Self("T");
    pub const U: Self = Self("U");
    pub const V: Self = Self("V");
    pub const W: Self = Self("W");
    pub const X: Self = Self("X");
    pub const Y: Self = Self("Y");
    pub const Z: Self = Self("Z");
    pub const F1: Self = Self("F1");
    pub const F2: Self = Self("F2");
    pub const F3: Self = Self("F3");
    pub const F4: Self = Self("F4");
    pub const F5: Self = Self("F5");
    pub const F6: Self = Self("F6");
    pub const F7: Self = Self("F7");
    pub const F8: Self = Self("F8");
    pub const F9: Self = Self("F9");
    pub const F10: Self = Self("F10");
    pub const F11: Self = Self("F11");
    pub const F12: Self = Self("F12");
    pub const F13: Self = Self("F13");
    pub const F14: Self = Self("F14");
    pub const F15: Self = Self("F15");
    pub const F16: Self = Self("F16");
    pub const F17: Self = Self("F17");
    pub const F18: Self = Self("F18");
    pub const F19: Self = Self("F19");
    pub const F20: Self = Self("F20");
    pub const F21: Self = Self("F21");
    pub const F22: Self = Self("F22");
    pub const F23: Self = Self("F23");
    pub const F24: Self = Self("F24");
    pub const F25: Self = Self("F25");
    pub const F26: Self = Self("F26");
    pub const F27: Self = Self("F27");
    pub const F28: Self = Self("F28");
    pub const F29: Self = Self("F29");
    pub const F30: Self = Self("F30");
    pub const F31: Self = Self("F31");
    pub const F32: Self = Self("F32");
    pub const F33: Self = Self("F33");
    pub const F34: Self = Self("F34");
    pub const F35: Self = Self("F35");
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
    pub(crate) const fn name(self) -> &'static str { self.0 }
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
    // Space is reliably delivered as a normal key event by egui in the game viewport.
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
        // Prefer the module-specific file. Fall back to the legacy global file
        // so existing users retain their previous mapping after upgrading.
        let contents = read_binding_file(&module_path)
            .or_else(|| read_binding_file(&directory.join("keybindings.conf")));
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

    pub(crate) fn control_for_virtual_key(&self, virtual_key: i32) -> Option<InputControl> {
        self.keys
            .iter()
            .position(|key| windows_virtual_key(*key) == virtual_key)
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
        Key::F29
        | Key::F30
        | Key::F31
        | Key::F32
        | Key::F33
        | Key::F34
        | Key::F35 => 0,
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
    fn defaults_keep_existing_layout() {
        let bindings = KeyBindings { keys: DEFAULTS };
        assert_eq!(bindings.control(Key::ArrowUp), Some(InputControl::Up));
        assert_eq!(bindings.control(Key::Z), Some(InputControl::Action1));
        assert_eq!(
            bindings.control(Key::Space),
            Some(InputControl::Select)
        );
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
    fn duplicate_key_is_rejected() {
        let mut bindings = KeyBindings { keys: DEFAULTS };
        assert_eq!(bindings.set(4, Key::ArrowUp), Err(0));
        assert_eq!(bindings.control(Key::Z), Some(InputControl::Action1));
    }

    #[test]
    fn duplicate_key_is_swapped_by_assign_or_swap() {
        let mut bindings = KeyBindings { keys: DEFAULTS };
        assert_eq!(bindings.assign_or_swap(4, Key::ArrowUp), Ok(Some(0)));
        assert_eq!(
            bindings.control(Key::ArrowUp),
            Some(InputControl::Action1)
        );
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
        assert_eq!(
            loaded_nes.control(Key::Q),
            Some(InputControl::Action1)
        );
        assert_eq!(loaded_gb.control(Key::Z), Some(InputControl::Action1));
        std::fs::remove_dir_all(root).unwrap();
    }
}
