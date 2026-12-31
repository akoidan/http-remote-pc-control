use anyhow::{Context, Result, bail};
use x11rb::connection::Connection;
use x11rb::protocol::xkb::{self, ConnectionExt as _};
use x11rb::protocol::xproto::{ConnectionExt as _, KEY_PRESS_EVENT, KEY_RELEASE_EVENT, Keycode, Keysym};
use x11rb::protocol::xtest::ConnectionExt as _;

use super::key_names::keysym;
use super::module::Linux;
use crate::KeyboardNative;

const SHIFT: Keysym = 0xffe1;

impl KeyboardNative for Linux {
    fn type_string(&self, text: &str) -> Result<()> {
        let keyboard = self.keyboard()?;
        let shift = keyboard.key_code(SHIFT).context("This keyboard has no key \"shift\"")?;
        // nothing is typed if some character can't be
        let keys = text.chars().map(|character| {
            let key = symbol_of(character).and_then(|symbol| keyboard.key_of(symbol));
            key.with_context(|| format!("This keyboard has no key for {character:?}"))
        });
        for (key, with_shift) in keys.collect::<Result<Vec<_>>>()? {
            if with_shift {
                self.key_event(shift, true)?;
            }
            self.key_event(key, true)?;
            self.key_event(key, false)?;
            if with_shift {
                self.key_event(shift, false)?;
            }
        }
        Ok(())
    }

    fn key_tap(&self, key: &str) -> Result<()> {
        let code = self.find_key(key)?;
        self.key_event(code, true)?;
        self.key_event(code, false)
    }

    fn key_toggle(&self, key: &str, down: bool) -> Result<()> {
        self.key_event(self.find_key(key)?, down)
    }

    fn set_keyboard_layout(&self, layout: &str) -> Result<()> {
        self.activate_layout(layout)
    }
}

impl Linux {
    fn find_key(&self, name: &str) -> Result<Keycode> {
        let symbol = keysym(name).with_context(|| format!("Linux doesn't have a code for the key {name}"))?;
        self.keyboard()?.key_code(symbol).with_context(|| format!("This keyboard has no key {name}"))
    }

    fn key_event(&self, key: Keycode, down: bool) -> Result<()> {
        let event = if down { KEY_PRESS_EVENT } else { KEY_RELEASE_EVENT };
        Ok(self.connection.xtest_fake_input(event, key, x11rb::CURRENT_TIME, x11rb::NONE, 0, 0, 0)?.check()?)
    }

    fn keyboard(&self) -> Result<Keyboard> {
        let setup = self.connection.setup();
        let count = setup.max_keycode - setup.min_keycode + 1;
        let mapping = self.connection.get_keyboard_mapping(setup.min_keycode, count)?.reply()?;
        Ok(Keyboard {
            first: setup.min_keycode,
            per_key: usize::from(mapping.keysyms_per_keycode).max(1),
            symbols: mapping.keysyms,
            layout: self.active_layout()?.into(),
        })
    }

    /// Number of the layout, starting with 0.
    pub fn active_layout(&self) -> Result<u8> {
        self.connection.xkb_use_extension(1, 0)?.reply()?;
        Ok(self.connection.xkb_get_state(xkb::ID::USE_CORE_KBD.into())?.reply()?.group.into())
    }
}

/// Letters, digits and punctuation have their ASCII code.
fn symbol_of(character: char) -> Option<Keysym> {
    match character {
        '\n' => Some(0xff0d),
        '\t' => Some(0xff09),
        ' '..='~' => Some(character.into()),
        _ => None,
    }
}

struct Keyboard {
    first: Keycode,
    per_key: usize,
    /// Every key has: 1st layout, 1st layout with Shift, 2nd layout, 2nd layout with Shift, and others.
    symbols: Vec<Keysym>,
    layout: usize,
}

impl Keyboard {
    /// The key and whether it needs Shift.
    fn key_of(&self, symbol: Keysym) -> Option<(Keycode, bool)> {
        let active = if self.layout < 2 { self.layout * 2 } else { 0 };
        let columns = [active, active + 1, 0, 1, 2, 3];
        columns.into_iter().find_map(|column| Some((self.key_in_column(symbol, column)?, column % 2 == 1)))
    }

    /// Any key that can produce it.
    fn key_code(&self, symbol: Keysym) -> Option<Keycode> {
        let others = || (0..self.per_key).find_map(|column| self.key_in_column(symbol, column));
        self.key_of(symbol).map(|(key, _)| key).or_else(others)
    }

    fn key_in_column(&self, symbol: Keysym, column: usize) -> Option<Keycode> {
        let index = self.symbols.chunks(self.per_key).position(|symbols| symbols.get(column) == Some(&symbol))?;
        Some(self.first + u8::try_from(index).ok()?)
    }
}

impl Linux {
    /// For desktops without an own way to do it.
    pub fn lock_layout(&self, index: usize) -> Result<()> {
        let Ok(index @ 0..=3) = u8::try_from(index) else { bail!("X11 only has 4 layouts") };
        self.connection.xkb_use_extension(1, 0)?.reply()?;
        let (keyboard, none) = (xkb::ID::USE_CORE_KBD.into(), 0_u16.into());
        self.connection.xkb_latch_lock_state(keyboard, none, none, true, index.into(), none, false, 0)?.check()?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_keys_of_the_active_layout() {
        // key 8: q in English, a in French. Key 9: a in English, q in French. Key 10: 1 and !
        let symbols = "qQaAaAqQ1!&1".chars().map(u32::from).collect::<Vec<_>>();
        let mut keyboard = Keyboard { first: 8, per_key: 4, symbols, layout: 0 };
        let key = |keyboard: &Keyboard, character| keyboard.key_of(symbol_of(character).unwrap());
        assert_eq!(key(&keyboard, 'a'), Some((9, false)));
        assert_eq!(key(&keyboard, 'A'), Some((9, true)));
        assert_eq!(key(&keyboard, '!'), Some((10, true)));
        keyboard.layout = 1;
        assert_eq!(key(&keyboard, 'a'), Some((8, false)));
        assert_eq!(key(&keyboard, '1'), Some((10, true)));
        assert_eq!(key(&keyboard, 'z'), None);
        assert_eq!(symbol_of('é'), None);
    }

    #[test]
    fn keys_without_a_code_are_unknown() {
        assert_eq!(["fn", "cmd", "menu"].map(keysym), [None; 3]);
        assert_eq!(keysym("'"), Some(0x27));
    }
}
