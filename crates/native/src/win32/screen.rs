use std::ffi::c_void;

use anyhow::{Context, Result, ensure};
use windows::Win32::Foundation::{HWND, RECT};
use windows::Win32::Graphics::Gdi::{
    BI_RGB, BITMAPINFO, BITMAPINFOHEADER, BitBlt, CreateCompatibleBitmap, CreateCompatibleDC, DIB_RGB_COLORS, DeleteDC,
    DeleteObject, GetDC, GetDIBits, HDC, ReleaseDC, SRCCOPY, SelectObject,
};
use windows::Win32::Storage::Xps::{PRINT_WINDOW_FLAGS, PrintWindow};
use windows::Win32::UI::WindowsAndMessaging::{GetWindowRect, IsHungAppWindow, IsIconic, PW_RENDERFULLCONTENT};

use super::failed;
use super::module::Win32;
use super::window::find_window;
use crate::{Bounds, ClipboardNative, Image, ScreenNative};

impl ClipboardNative for Win32 {}

impl ScreenNative for Win32 {
    fn capture_screen(&self, area: Bounds) -> Result<Image> {
        draw(area.width, area.height, |screen, image| {
            let copy = unsafe { BitBlt(image, 0, 0, area.width, area.height, Some(screen), area.x, area.y, SRCCOPY) };
            copy.context("Windows doesn't allow to read the screen, e.g. because it's locked")
        })
    }

    /// Also works if other windows cover it.
    fn capture_window(&self, wid: i64) -> Result<Image> {
        let window: HWND = find_window(wid).context("Window with current id not found")?;
        ensure!(!unsafe { IsIconic(window) }.as_bool(), "The window is minimized, there is nothing to see");
        // it has to draw itself, and this thread would wait for it
        ensure!(!unsafe { IsHungAppWindow(window) }.as_bool(), "The window doesn't respond");
        let mut rect = RECT::default();
        unsafe { GetWindowRect(window, &mut rect) }.map_err(failed("GetWindowRect"))?;
        let Bounds { width, height, .. } = rect.into();
        draw(width, height, |_, image| {
            let drawn = unsafe { PrintWindow(window, image, PRINT_WINDOW_FLAGS(PW_RENDERFULLCONTENT)) };
            drawn.ok().context("The window can't be captured")
        })
    }
}

/// `work` gets the screen and an empty image.
fn draw(width: i32, height: i32, work: impl FnOnce(HDC, HDC) -> Result<()>) -> Result<Image> {
    ensure!(width > 0 && height > 0, "There is nothing to see, the size is {width}x{height}");
    // SAFETY: everything that's made here is also released here, in the opposite order
    unsafe {
        let screen = GetDC(None);
        let memory = CreateCompatibleDC(Some(screen));
        let bitmap = CreateCompatibleBitmap(screen, width, height);
        let before = SelectObject(memory, bitmap.into());
        let drawn = work(screen, memory);
        // Windows only reads bitmaps that aren't selected
        SelectObject(memory, before);
        let mut info = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: width,
                // negative: the first row is at the top
                biHeight: -height,
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB.0,
                ..Default::default()
            },
            ..Default::default()
        };
        let mut pixels = vec![0_u8; width as usize * height as usize * 4];
        let pointer = pixels.as_mut_ptr().cast::<c_void>();
        let rows = GetDIBits(memory, bitmap, 0, height as u32, Some(pointer), &mut info, DIB_RGB_COLORS);
        let _ = DeleteObject(bitmap.into());
        let _ = DeleteDC(memory);
        ReleaseDC(None, screen);
        drawn?;
        ensure!(rows == height, "Windows returned {rows} rows instead of {height}");
        Image::from_pixels(width as u32, height as u32, &pixels, |pixel| [pixel[2], pixel[1], pixel[0]])
    }
}
