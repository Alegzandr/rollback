//! The global shortcut. Windows itself watches for it, whichever program is in front.

use std::{fmt, str::FromStr, time::Duration};

use anyhow::{Context, Result};
use serde::Deserialize;
use windows::Win32::UI::{
    Input::KeyboardAndMouse::{
        HOT_KEY_MODIFIERS, MOD_ALT, MOD_CONTROL, MOD_NOREPEAT, MOD_SHIFT, MOD_WIN, RegisterHotKey, UnregisterHotKey,
    },
    WindowsAndMessaging::{MSG, MsgWaitForMultipleObjects, PM_REMOVE, PeekMessageW, QS_ALLINPUT, WM_HOTKEY},
};

/// Any number works: there is only one shortcut.
const ID: i32 = 1;

/// Virtual-key codes of the keys with a name. Letters, digits and F1 to F24 are computed.
const NAMED_KEYS: [(&str, u32); 26] = [
    ("Backspace", 0x08),
    ("Tab", 0x09),
    ("Enter", 0x0D),
    ("Pause", 0x13),
    ("Space", 0x20),
    ("PageUp", 0x21),
    ("PageDown", 0x22),
    ("End", 0x23),
    ("Home", 0x24),
    ("Left", 0x25),
    ("Up", 0x26),
    ("Right", 0x27),
    ("Down", 0x28),
    ("PrintScreen", 0x2C),
    ("Insert", 0x2D),
    ("Delete", 0x2E),
    ("NumMultiply", 0x6A),
    ("NumAdd", 0x6B),
    ("NumSubtract", 0x6D),
    ("NumDecimal", 0x6E),
    ("NumDivide", 0x6F),
    ("ScrollLock", 0x91),
    ("MediaNext", 0xB0),
    ("MediaPrevious", 0xB1),
    ("MediaStop", 0xB2),
    ("MediaPlay", 0xB3),
];

const MODIFIERS: [(&str, HOT_KEY_MODIFIERS); 4] =
    [("Ctrl", MOD_CONTROL), ("Alt", MOD_ALT), ("Shift", MOD_SHIFT), ("Win", MOD_WIN)];

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(try_from = "String")]
pub struct Shortcut {
    modifiers: HOT_KEY_MODIFIERS,
    key: u32,
}

impl Default for Shortcut {
    fn default() -> Self {
        Self { modifiers: HOT_KEY_MODIFIERS(0), key: 0x77 }
    }
}

impl FromStr for Shortcut {
    type Err = String;

    fn from_str(text: &str) -> Result<Self, String> {
        let mut parts: Vec<_> = text.split('+').map(str::trim).collect();
        let key = parts.pop().unwrap_or_default();
        let mut modifiers = HOT_KEY_MODIFIERS(0);
        for part in parts {
            let found = MODIFIERS.iter().find(|(name, _)| name.eq_ignore_ascii_case(part));
            modifiers |= found.ok_or_else(|| format!("\"{part}\" is not Ctrl, Alt, Shift or Win"))?.1;
        }
        Ok(Self { modifiers, key: key_code(key)? })
    }
}

impl TryFrom<String> for Shortcut {
    type Error = String;

    fn try_from(text: String) -> Result<Self, String> {
        text.parse()
    }
}

fn key_code(name: &str) -> Result<u32, String> {
    let unknown = || format!("unknown key: \"{name}\"");
    if let Some((_, code)) = NAMED_KEYS.iter().find(|(known, _)| known.eq_ignore_ascii_case(name)) {
        return Ok(*code);
    }
    let upper = name.to_ascii_uppercase();
    if let [letter @ (b'A'..=b'Z' | b'0'..=b'9')] = upper.as_bytes() {
        return Ok(u32::from(*letter));
    }
    if let Some(digit) = upper.strip_prefix("NUM") {
        let digit: u32 = digit.parse().map_err(|_| unknown())?;
        return if digit <= 9 { Ok(0x60 + digit) } else { Err(unknown()) };
    }
    match upper.strip_prefix('F').and_then(|number| number.parse().ok()) {
        Some(12) => Err("Windows reserves F12, choose another key".into()),
        Some(number @ 1..=24) => Ok(0x6F + number),
        _ => Err(unknown()),
    }
}

impl fmt::Display for Shortcut {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        for (name, modifier) in MODIFIERS {
            if self.modifiers.contains(modifier) {
                write!(f, "{name}+")?;
            }
        }
        if let Some((name, _)) = NAMED_KEYS.iter().find(|(_, code)| *code == self.key) {
            return f.write_str(name);
        }
        match self.key {
            0x60..=0x69 => write!(f, "Num{}", self.key - 0x60),
            0x70..=0x87 => write!(f, "F{}", self.key - 0x6F),
            key => write!(f, "{}", char::from_u32(key).unwrap_or('?')),
        }
    }
}

/// A shortcut in use. It belongs to the thread that registered it, which must call `wait`.
pub struct Registration;

impl Registration {
    /// Fails when another program already uses the shortcut.
    pub fn new(shortcut: &Shortcut) -> Result<Self> {
        // SAFETY: no pointer involved. Without a window, presses go to this thread.
        unsafe { RegisterHotKey(None, ID, shortcut.modifiers | MOD_NOREPEAT, shortcut.key) }
            .with_context(|| format!("{shortcut} is not available, another program probably uses it"))?;
        Ok(Self)
    }
}

impl Drop for Registration {
    fn drop(&mut self) {
        // SAFETY: no pointer involved.
        let _ = unsafe { UnregisterHotKey(None, ID) };
    }
}

/// Waits for the shortcut, at most this long. Returns whether it was pressed.
pub fn wait(timeout: Duration) -> bool {
    let mut message = MSG::default();
    let mut pressed = false;
    // SAFETY: the message is local, and no handle is passed.
    unsafe {
        MsgWaitForMultipleObjects(None, false, timeout.as_millis() as u32, QS_ALLINPUT);
        while PeekMessageW(&mut message, None, 0, 0, PM_REMOVE).as_bool() {
            pressed |= message.message == WM_HOTKEY;
        }
    }
    pressed
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shortcuts_are_read_and_written() {
        for (text, clean) in [
            ("F8", "F8"),
            ("f24", "F24"),
            ("shift + ctrl+a", "Ctrl+Shift+A"),
            ("Alt+Win+5", "Alt+Win+5"),
            ("num7", "Num7"),
            ("numadd", "NumAdd"),
            ("pageup", "PageUp"),
        ] {
            assert_eq!(text.parse::<Shortcut>().unwrap().to_string(), clean);
        }
        assert_eq!(Shortcut::default().to_string(), "F8");
    }

    #[test]
    fn mistakes_are_reported() {
        for text in ["", "F0", "F25", "F12", "Ctrl+", "Ctrl", "Hyper+A", "Num10", "é", "A+B"] {
            assert!(text.parse::<Shortcut>().is_err(), "{text}");
        }
    }
}
