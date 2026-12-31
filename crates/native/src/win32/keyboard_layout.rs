use std::ffi::c_void;

use anyhow::{Result, ensure};
use windows::Win32::Foundation::{LPARAM, WPARAM};
use windows::Win32::System::Threading::{AttachThreadInput, GetCurrentThreadId};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    ACTIVATE_KEYBOARD_LAYOUT_FLAGS, ActivateKeyboardLayout, GetKeyboardLayout, GetKeyboardLayoutList, HKL,
    KLF_ACTIVATE, KLF_REORDER, KLF_SETFORPROCESS, KLF_SUBSTITUTE_OK, LoadKeyboardLayoutW, VIRTUAL_KEY, VkKeyScanExW,
};
use windows::Win32::UI::WindowsAndMessaging::{
    GetForegroundWindow, GetWindowThreadProcessId, PostMessageW, SPI_SETDEFAULTINPUTLANG, SPIF_SENDCHANGE,
    SystemParametersInfoW, WM_INPUTLANGCHANGEREQUEST,
};
use windows::core::HSTRING;

use super::failed;

/// Bits of `VkKeyScanExW`.
pub const WINDOWS_SHIFT: u8 = 1;
pub const WINDOWS_CONTROL: u8 = 2;
pub const WINDOWS_ALT: u8 = 4;

pub fn of_this_thread() -> HKL {
    unsafe { GetKeyboardLayout(0) }
}

pub fn of_active_window() -> HKL {
    // without a window it's 0, this thread
    unsafe { GetKeyboardLayout(GetWindowThreadProcessId(GetForegroundWindow(), None)) }
}

/// `id` like `00000409`.
pub fn load(id: &str) -> Result<HKL> {
    unsafe {
        LoadKeyboardLayoutW(&HSTRING::from(id), ACTIVATE_KEYBOARD_LAYOUT_FLAGS(KLF_ACTIVATE.0 | KLF_SUBSTITUTE_OK.0))
    }
    .map_err(failed("LoadKeyboardLayout"))
}

/// The layout this character is usually typed with.
pub fn for_character(character: char) -> HKL {
    let id = match character {
        '\u{0400}'..='\u{04FF}' => "00000419",
        '\u{0500}'..='\u{052F}' => "00000422",
        'À'..='Å' => "0000040c",
        'Ö'..='Ü' => "00000407",
        '\u{3040}'..='\u{30FF}' => "00000411",
        '\u{4E00}'..='\u{9FFF}' => "00000804",
        '\u{AC00}'..='\u{D7AF}' => "00000412",
        _ => "00000409",
    };
    load(id).ok().filter(|layout| is_installed(*layout)).unwrap_or_else(of_this_thread)
}

fn is_installed(layout: HKL) -> bool {
    let mut layouts = [HKL::default(); 256];
    let count = unsafe { GetKeyboardLayoutList(Some(&mut layouts)) };
    layouts[..count as usize].contains(&layout)
}

/// The key and the bits of its modifiers.
pub fn key_of(character: char, layout: HKL) -> Option<(VIRTUAL_KEY, u8)> {
    let unit = u16::try_from(u32::from(character)).ok()?;
    let [key, modifiers] = unsafe { VkKeyScanExW(unit, layout) }.to_le_bytes();
    (key != 0xff || modifiers != 0xff).then_some((VIRTUAL_KEY(key.into()), modifiers))
}

/// For the active window and for this process.
pub fn activate(layout: HKL) -> Result<()> {
    ensure!(is_installed(layout), "Current keyboard layout is not installed or not found");
    unsafe {
        let window = GetForegroundWindow();
        let thread = GetWindowThreadProcessId(window, None);
        if thread != 0 && AttachThreadInput(GetCurrentThreadId(), thread, true).as_bool() {
            let pointer = (&raw const layout).cast_mut().cast::<c_void>();
            let default = SystemParametersInfoW(SPI_SETDEFAULTINPUTLANG, 0, Some(pointer), SPIF_SENDCHANGE);
            let window = PostMessageW(Some(window), WM_INPUTLANGCHANGEREQUEST, WPARAM(0), LPARAM(layout.0 as isize));
            let _ = AttachThreadInput(GetCurrentThreadId(), thread, false);
            if let Err(e) = default.and(window) {
                tracing::warn!("The active window may keep its keyboard layout: {e}");
            }
        }
        let _ = ActivateKeyboardLayout(layout, ACTIVATE_KEYBOARD_LAYOUT_FLAGS(KLF_SETFORPROCESS.0 | KLF_REORDER.0));
    }
    Ok(())
}
