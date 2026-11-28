//! Parses hotkeys such as `F8` or `Ctrl+Shift+S`.

use std::fmt;
use std::str::FromStr;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Key {
    /// An upper case letter or a digit.
    Char(char),
    /// F1 to F24.
    Function(u8),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Hotkey {
    pub ctrl: bool,
    pub alt: bool,
    pub shift: bool,
    /// The Windows, Command or Super key.
    pub meta: bool,
    pub key: Key,
}

impl FromStr for Hotkey {
    type Err = String;

    fn from_str(text: &str) -> Result<Self, String> {
        let invalid = || format!("\"{text}\" is not a hotkey. Try \"F8\" or \"Ctrl+Shift+S\".");
        let mut parts = text.split('+').map(str::trim);
        let key = parts.next_back().ok_or_else(invalid)?.to_ascii_uppercase();
        let mut chars = key.chars();
        let key = match (chars.next(), chars.as_str()) {
            (Some(c), "") if c.is_ascii_alphanumeric() => Key::Char(c),
            (Some('F'), number) => match number.parse() {
                Ok(n @ 1..=24) => Key::Function(n),
                _ => return Err(invalid()),
            },
            _ => return Err(invalid()),
        };
        let mut hotkey = Hotkey {
            ctrl: false,
            alt: false,
            shift: false,
            meta: false,
            key,
        };
        for part in parts {
            match part.to_ascii_lowercase().as_str() {
                "ctrl" | "control" => hotkey.ctrl = true,
                "alt" => hotkey.alt = true,
                "shift" => hotkey.shift = true,
                "win" | "super" | "cmd" | "meta" => hotkey.meta = true,
                _ => return Err(invalid()),
            }
        }
        // A bare letter would be taken away from every other program.
        let bare = !(hotkey.ctrl || hotkey.alt || hotkey.meta);
        if bare && matches!(key, Key::Char(_)) {
            return Err(format!("\"{text}\" needs Ctrl, Alt or Win in front of it."));
        }
        Ok(hotkey)
    }
}

impl fmt::Display for Hotkey {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        for (on, name) in [
            (self.ctrl, "Ctrl+"),
            (self.alt, "Alt+"),
            (self.shift, "Shift+"),
            (self.meta, "Win+"),
        ] {
            if on {
                f.write_str(name)?;
            }
        }
        match self.key {
            Key::Char(c) => write!(f, "{c}"),
            Key::Function(n) => write!(f, "F{n}"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_and_prints() {
        for text in ["F8", "Ctrl+Shift+S", "Alt+F10", "Win+9"] {
            assert_eq!(text.parse::<Hotkey>().unwrap().to_string(), text);
        }
    }

    #[test]
    fn rejects_nonsense_and_bare_letters() {
        for text in ["", "F25", "S", "Shift+S", "Hyper+F1", "Ctrl+", "é"] {
            assert!(text.parse::<Hotkey>().is_err(), "{text}");
        }
    }
}
