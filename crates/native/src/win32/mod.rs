#![allow(unsafe_code)]

pub mod file;
mod key_names;
mod keyboard;
mod keyboard_layout;
mod layout_names;
pub mod module;
mod monitor;
mod mouse;
pub mod process;
mod screen;
pub mod startup;
mod window;

use anyhow::{Error, anyhow};
use windows::Win32::Foundation::{CloseHandle, HANDLE, WIN32_ERROR};
use windows::Win32::UI::Input::KeyboardAndMouse::{INPUT, SendInput};

/// Closes itself.
pub struct Handle(HANDLE);

impl Drop for Handle {
    fn drop(&mut self) {
        let _ = unsafe { CloseHandle(self.0) };
    }
}

/// `OpenProcess failed err=5`
fn failed(function: &str) -> impl FnOnce(windows::core::Error) -> Error {
    move |e| match WIN32_ERROR::from_error(&e) {
        Some(code) => anyhow!("{function} failed err={}", code.0),
        None => anyhow!("{function} failed: {e}"),
    }
}

fn send_input(inputs: &[INPUT]) -> bool {
    let sent = unsafe { SendInput(inputs, size_of::<INPUT>() as i32) };
    if sent as usize != inputs.len() {
        // e.g. the screen is locked
        tracing::warn!("Windows blocked the input");
    }
    sent as usize == inputs.len()
}
