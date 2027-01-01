use anyhow::{Context, Result};
use objc2_app_kit::{NSEvent, NSEventModifierFlags, NSEventType};
use objc2_core_foundation::CGPoint;
use objc2_core_graphics::{CGEvent, CGEventFlags, CGEventTapLocation};

use super::key_names::{Key, OPTION, SHIFT, find_key};
use super::keyboard_layout::{self, KeyTable};
use super::module::Mac;
use crate::KeyboardNative;

/// `NX_SUBTYPE_AUX_CONTROL_BUTTONS` of `IOLLEvent.h`.
const MEDIA_KEYS: i16 = 8;

impl KeyboardNative for Mac {
    fn type_string(&self, text: &str) -> Result<()> {
        let keys = KeyTable::of_active_layout();
        for character in text.chars() {
            let (code, modifiers) = match character {
                '\n' => (0x24, 0),
                '\t' => (0x30, 0),
                // characters without a key are only text
                _ => keys.key_of(character).unwrap_or((0, 0)),
            };
            let held = [("shift", SHIFT), ("alt", OPTION)].into_iter().filter(|(_, flag)| modifiers & flag != 0);
            for (name, _) in held.clone() {
                self.key_toggle(name, true)?;
            }
            for down in [true, false] {
                let event = self.key_event(code, 0, down)?;
                if !character.is_control() {
                    let text = character.encode_utf16(&mut [0; 2]).to_vec();
                    // SAFETY: the length is right, and the event copies the text
                    unsafe { CGEvent::keyboard_set_unicode_string(Some(&event), text.len() as _, text.as_ptr()) };
                }
                post(&event);
            }
            for (name, _) in held.rev() {
                self.key_toggle(name, false)?;
            }
        }
        Ok(())
    }

    fn key_tap(&self, key: &str) -> Result<()> {
        self.key_toggle(key, true)?;
        self.key_toggle(key, false)
    }

    fn key_toggle(&self, key: &str, down: bool) -> Result<()> {
        match find_key(key).with_context(|| format!("macOS doesn't have a code for the key {key}"))? {
            Key::Normal(code, flags) => post(&*self.key_event(code, flags, down)?),
            Key::Modifier(code, flags) => {
                let held = self.held_modifiers.get();
                self.held_modifiers.set(if down { held | flags } else { without(held, flags) });
                post(&*self.key_event(code, 0, down)?);
            }
            Key::Media(key) => press_media_key(key, down)?,
        }
        Ok(())
    }

    fn set_keyboard_layout(&self, layout: &str) -> Result<()> {
        keyboard_layout::activate(layout)
    }
}

impl Mac {
    fn key_event(&self, code: u16, flags: u64, down: bool) -> Result<objc2_core_foundation::CFRetained<CGEvent>> {
        let event = CGEvent::new_keyboard_event(Some(&self.source), code, down).context("Unable to create a key")?;
        CGEvent::set_flags(Some(&event), CGEventFlags::from_bits_retain(self.held_modifiers.get() | flags));
        Ok(event)
    }
}

pub fn post(event: &CGEvent) {
    CGEvent::post(CGEventTapLocation::HIDEventTap, Some(event));
}

/// Releasing the left Shift keeps the flag if the right one is still held.
fn without(held: u64, released: u64) -> u64 {
    /// Bits of single keys: left and right Control, Shift, Command and Option.
    const KEYS: [(u64, u64); 4] = [(1 << 18, 0x2001), (1 << 17, 0x6), (1 << 20, 0x18), (1 << 19, 0x60)];
    let left = held & !(released & 0xffff);
    let both = KEYS.iter().filter(|(flag, keys)| released & flag != 0 && left & keys != 0);
    left & !(released & !0xffff) | both.fold(0, |all, (flag, _)| all | flag)
}

fn press_media_key(key: u8, down: bool) -> Result<()> {
    let state = if down { 0xa } else { 0xb };
    let event = NSEvent::otherEventWithType_location_modifierFlags_timestamp_windowNumber_context_subtype_data1_data2(
        NSEventType::SystemDefined,
        CGPoint::ZERO,
        NSEventModifierFlags::from_bits_retain(state << 8),
        0.0,
        0,
        None,
        MEDIA_KEYS,
        (isize::from(key) << 16) | ((state as isize) << 8),
        -1,
    );
    post(&*event.and_then(|event| event.CGEvent()).context("Unable to create a media key")?);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::super::key_names::CONTROL;
    use super::*;

    #[test]
    fn a_modifier_stays_while_one_of_its_keys_is_held() {
        let (left, right, control) = (SHIFT | 0x2, SHIFT | 0x4, CONTROL | 0x1);
        assert_eq!(without(left | right | control, left), right | control);
        assert_eq!(without(right | control, right), control);
        assert_eq!(without(control, control), 0);
    }

    #[test]
    fn keys_that_macs_dont_have_are_unknown() {
        for name in ["f21", "print_screen", "scroll_lock", "audio_repeat", "nope"] {
            assert!(find_key(name).is_none(), "{name}");
        }
    }
}
