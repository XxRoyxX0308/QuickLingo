//! Key combinations that work while another app is in front.

use serde::{Deserialize, Serialize};
use windows::Win32::Foundation::HWND;
use windows::Win32::UI::Input::KeyboardAndMouse::*;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Shortcut {
    pub ctrl: bool,
    pub alt: bool,
    pub shift: bool,
    /// The number that Windows has for the key. Letters and digits have the one of their
    /// capital letter.
    pub key: u16,
}

impl Default for Shortcut {
    fn default() -> Shortcut {
        Shortcut::alt('Q')
    }
}

impl Shortcut {
    pub const fn alt(letter: char) -> Shortcut {
        Shortcut {
            ctrl: false,
            alt: true,
            shift: false,
            key: letter as u16,
        }
    }

    /// The names of all its keys, such as "Alt" and "Q".
    pub fn names(&self) -> Vec<String> {
        let held = [
            (self.ctrl, "Ctrl"),
            (self.alt, "Alt"),
            (self.shift, "Shift"),
        ];
        let held = held.iter().filter(|(is_used, _)| *is_used);
        let mut names: Vec<String> = held.map(|(_, name)| name.to_string()).collect();
        names.push(match self.key {
            0x30..=0x39 | 0x41..=0x5A => (self.key as u8 as char).to_string(),
            0x70..=0x87 => format!("F{}", self.key - 0x6F),
            _ => "?".to_owned(),
        });
        names
    }

    /// Whether the keys can be used without getting in the way of normal typing.
    pub fn is_sensible(&self) -> bool {
        let is_function_key = (0x70..=0x87).contains(&self.key);
        self.ctrl || self.alt || is_function_key
    }

    /// Asks Windows to tell the window when the keys are pressed. Fails if another app has them.
    pub fn register(&self, window: HWND, id: i32) -> bool {
        let mut held = MOD_NOREPEAT;
        for (is_used, key) in [
            (self.ctrl, MOD_CONTROL),
            (self.alt, MOD_ALT),
            (self.shift, MOD_SHIFT),
        ] {
            if is_used {
                held |= key;
            }
        }
        unsafe { RegisterHotKey(Some(window), id, held, self.key as u32).is_ok() }
    }

    pub fn unregister(window: HWND, id: i32) {
        let _ = unsafe { UnregisterHotKey(Some(window), id) };
    }

    /// Whether all of its keys are down right now.
    pub fn is_held(&self) -> bool {
        let is_down = |key: u16| unsafe { GetAsyncKeyState(key as i32) } < 0;
        is_down(self.key)
            && (!self.ctrl || is_down(VK_CONTROL.0))
            && (!self.alt || is_down(VK_MENU.0))
            && (!self.shift || is_down(VK_SHIFT.0))
    }

    /// Apps open their menu when Alt is pressed and let go alone, and they do not get to see the
    /// other key. This presses a key without any meaning, so that Alt was not alone.
    pub fn keep_menus_closed(&self) {
        if !self.alt {
            return;
        }
        let press = |flags| INPUT {
            r#type: INPUT_KEYBOARD,
            Anonymous: INPUT_0 {
                ki: KEYBDINPUT {
                    wVk: VIRTUAL_KEY(0xE8),
                    dwFlags: flags,
                    ..Default::default()
                },
            },
        };
        let keys = [press(KEYBD_EVENT_FLAGS(0)), press(KEYEVENTF_KEYUP)];
        unsafe { SendInput(&keys, size_of::<INPUT>() as i32) };
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_of_keys() {
        assert_eq!(Shortcut::alt('Q').names(), ["Alt", "Q"]);
        let keys = Shortcut {
            ctrl: true,
            alt: false,
            shift: true,
            key: 0x78,
        };
        assert_eq!(keys.names(), ["Ctrl", "Shift", "F9"]);
        assert!(keys.is_sensible());
        let shift = Shortcut {
            ctrl: false,
            key: 0x41,
            ..keys
        };
        assert!(!shift.is_sensible());
    }
}
