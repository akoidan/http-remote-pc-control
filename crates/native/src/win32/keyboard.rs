use std::thread::sleep;
use std::time::Duration;

use anyhow::{Context, Result, ensure};
use tracing::info;
use windows::Win32::UI::Input::KeyboardAndMouse::*;

use super::key_names::key_code;
use super::keyboard_layout::{self, WINDOWS_ALT, WINDOWS_CONTROL, WINDOWS_SHIFT};
use super::module::Win32;
use super::{layout_names, send_input};
use crate::KeyboardNative;

impl KeyboardNative for Win32 {
    fn type_string(&self, text: &str) -> Result<()> {
        disable_caps_lock();
        let mut current = keyboard_layout::of_active_window();
        for character in text.chars() {
            let needed = keyboard_layout::for_character(character);
            if needed != current {
                info!("Switching keyboard layout from {:?} to {:?} for {character:?}", current.0, needed.0);
                keyboard_layout::activate(needed)?;
                current = needed;
                // otherwise the first letter would still have the old one
                sleep(Duration::from_millis(50));
            }
            if let Some((key, modifiers)) = keyboard_layout::key_of(character, current) {
                let mut keys = modifier_keys(modifiers);
                keys.push(key);
                keys.iter().for_each(|&key| key_event(key, true));
                key_event(key, false);
                keys[..keys.len() - 1].iter().for_each(|&key| key_event(key, false));
            } else {
                // no such key in this layout, e.g. an emoji or a Ukrainian letter
                type_unicode(character);
            }
        }
        Ok(())
    }

    fn key_tap(&self, key: &str) -> Result<()> {
        let key = find_key(key)?;
        key_event(key, true);
        key_event(key, false);
        Ok(())
    }

    fn key_toggle(&self, key: &str, down: bool) -> Result<()> {
        key_event(find_key(key)?, down);
        Ok(())
    }

    fn set_keyboard_layout(&self, layout: &str) -> Result<()> {
        let id = layout_names::keyboard_id(layout)
            .with_context(|| format!("Windows doesn't have a keyboard for the layout {layout}"))?;
        keyboard_layout::activate(keyboard_layout::load(id)?)
    }
}

fn find_key(name: &str) -> Result<VIRTUAL_KEY> {
    let mut characters = name.chars();
    if let (Some(character), None) = (characters.next(), characters.next())
        && let Some((key, _)) = keyboard_layout::key_of(character, keyboard_layout::of_this_thread())
    {
        return Ok(key);
    }
    let code = key_code(name).filter(|&code| code != 0);
    let code = code.with_context(|| format!("Windows doesn't have a code for the key {name}"))?;
    ensure!(code <= 0xff, "Wrong code of the key {name}");
    Ok(VIRTUAL_KEY(code as u16))
}

fn modifier_keys(modifiers: u8) -> Vec<VIRTUAL_KEY> {
    let keys = [(WINDOWS_SHIFT, VK_LSHIFT), (WINDOWS_CONTROL, VK_LCONTROL), (WINDOWS_ALT, VK_LMENU)];
    keys.into_iter().filter(|(bit, _)| modifiers & bit != 0).map(|(_, key)| key).collect()
}

fn key_event(key: VIRTUAL_KEY, down: bool) {
    send_input(&[key_input(key, down)]);
}

/// Games read scan codes and ignore events that only have a key code.
fn key_input(key: VIRTUAL_KEY, down: bool) -> INPUT {
    let scan = unsafe { MapVirtualKeyW(key.0.into(), MAPVK_VK_TO_VSC) };
    let mut flags = KEYEVENTF_SCANCODE;
    if is_extended(key) {
        flags |= KEYEVENTF_EXTENDEDKEY;
    }
    if !down {
        flags |= KEYEVENTF_KEYUP;
    }
    keyboard_input(KEYBDINPUT { wVk: key, wScan: scan as u16, dwFlags: flags, ..Default::default() })
}

fn is_extended(key: VIRTUAL_KEY) -> bool {
    matches!(
        key,
        VK_RCONTROL
            | VK_SNAPSHOT
            | VK_RMENU
            | VK_PAUSE
            | VK_HOME
            | VK_UP
            | VK_PRIOR
            | VK_LEFT
            | VK_RIGHT
            | VK_END
            | VK_DOWN
            | VK_NEXT
            | VK_INSERT
            | VK_DELETE
            | VK_LWIN
            | VK_RWIN
            | VK_APPS
            | VK_VOLUME_MUTE
            | VK_VOLUME_DOWN
            | VK_VOLUME_UP
            | VK_MEDIA_NEXT_TRACK
            | VK_MEDIA_PREV_TRACK
            | VK_MEDIA_STOP
            | VK_MEDIA_PLAY_PAUSE
    )
}

fn type_unicode(character: char) {
    for &unit in character.encode_utf16(&mut [0; 2]).iter() {
        for flags in [KEYEVENTF_UNICODE, KEYEVENTF_UNICODE | KEYEVENTF_KEYUP] {
            send_input(&[keyboard_input(KEYBDINPUT { wScan: unit, dwFlags: flags, ..Default::default() })]);
        }
    }
}

pub fn keyboard_input(ki: KEYBDINPUT) -> INPUT {
    INPUT { r#type: INPUT_KEYBOARD, Anonymous: INPUT_0 { ki } }
}

/// It would change the case of the text.
fn disable_caps_lock() {
    if unsafe { GetKeyState(VK_CAPITAL.0.into()) } & 1 == 0 {
        return;
    }
    info!("Caps Lock is ON, turning it OFF to ensure correct typing");
    let press = KEYBDINPUT { wVk: VK_CAPITAL, ..Default::default() };
    send_input(&[keyboard_input(press), keyboard_input(KEYBDINPUT { dwFlags: KEYEVENTF_KEYUP, ..press })]);
    sleep(Duration::from_millis(50));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keys_are_sent_as_scan_codes() {
        let event = |name: &str, down: bool| {
            let input = key_input(find_key(name).unwrap(), down);
            let ki = unsafe { input.Anonymous.ki };
            (ki.wScan, ki.dwFlags)
        };
        assert_eq!(event("f5", true), (0x3f, KEYEVENTF_SCANCODE));
        assert_eq!(event("f5", false), (0x3f, KEYEVENTF_SCANCODE | KEYEVENTF_KEYUP));
        assert_eq!(event("alt", true), (0x38, KEYEVENTF_SCANCODE));
        assert_eq!(event("right_alt", true), (0x38, KEYEVENTF_SCANCODE | KEYEVENTF_EXTENDEDKEY));
        assert_eq!(event("page_up", true), (0x49, KEYEVENTF_SCANCODE | KEYEVENTF_EXTENDEDKEY));
        assert_eq!(event("numpad_9", true), (0x49, KEYEVENTF_SCANCODE));
        assert_eq!(event("3", true), (0x04, KEYEVENTF_SCANCODE));
        assert_eq!(event("a", true), (0x1e, KEYEVENTF_SCANCODE));
    }

    #[test]
    fn keys_without_a_code_are_errors() {
        for name in ["fn", "cmd", "lights_kbd_up", "audio_rewind"] {
            assert!(find_key(name).unwrap_err().to_string().contains(name));
        }
    }
}
