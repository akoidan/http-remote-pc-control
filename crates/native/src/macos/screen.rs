use std::ffi::c_void;
use std::ptr::NonNull;

use anyhow::{Context, Result, bail, ensure};
use objc2_core_foundation::{CFRetained, CGPoint, CGRect, CGSize};
#[expect(deprecated, reason = "the replacement needs macOS 14 and waits for callbacks")]
use objc2_core_graphics::CGWindowListCreateImage;
use objc2_core_graphics::{
    CGColorSpace, CGContext, CGImage, CGImageAlphaInfo, CGPreflightScreenCaptureAccess, CGRequestScreenCaptureAccess,
    CGWindowImageOption, CGWindowListOption,
};

use super::module::Mac;
use crate::{Bounds, ClipboardNative, Image, ScreenNative, WindowNative};

// `objc2-core-graphics` doesn't have it
unsafe extern "C" {
    fn CGBitmapContextCreate(
        data: *mut c_void,
        width: usize,
        height: usize,
        bits_per_component: usize,
        bytes_per_row: usize,
        space: Option<&CGColorSpace>,
        bitmap_info: u32,
    ) -> Option<NonNull<CGContext>>;
}

impl ClipboardNative for Mac {}

impl ScreenNative for Mac {
    fn capture_screen(&self, area: Bounds) -> Result<Image> {
        let origin = CGPoint { x: area.x.into(), y: area.y.into() };
        let rect = CGRect { origin, size: CGSize { width: area.width.into(), height: area.height.into() } };
        capture(rect, CGWindowListOption::OptionOnScreenOnly, 0, area)
    }

    /// Also works if other windows cover it.
    fn capture_window(&self, wid: i64) -> Result<Image> {
        let bounds = self.get_window_info(wid)?.bounds;
        // the system takes the bounds of the window
        let infinity = CGPoint { x: f64::INFINITY, y: f64::INFINITY };
        let null = CGRect { origin: infinity, size: CGSize { width: 0.0, height: 0.0 } };
        capture(null, CGWindowListOption::OptionIncludingWindow, wid.try_into()?, bounds)
    }
}

fn capture(rect: CGRect, windows: CGWindowListOption, wid: u32, size: Bounds) -> Result<Image> {
    if !CGPreflightScreenCaptureAccess() {
        // shows the system dialog, but only once
        CGRequestScreenCaptureAccess();
        bail!(
            "macOS doesn't allow it yet: turn it on in System Settings, Privacy & Security, Screen Recording, and start \
             the app again"
        );
    }
    // a Retina display has more pixels than points, and the mouse uses points
    let options = CGWindowImageOption::BoundsIgnoreFraming | CGWindowImageOption::NominalResolution;
    #[expect(deprecated, reason = "see above")]
    let image = CGWindowListCreateImage(rect, windows, wid, options);
    read(&*image.context("There is nothing to see")?, size)
}

fn read(image: &CGImage, Bounds { width, height, .. }: Bounds) -> Result<Image> {
    ensure!(width > 0 && height > 0, "There is nothing to see, the size is {width}x{height}");
    let (columns, rows) = (width as usize, height as usize);
    let mut pixels = vec![0_u8; columns * rows * 4];
    let colors = CGColorSpace::new_device_rgb().context("Unable to create an image")?;
    // red, green, blue and an unused byte
    let format = CGImageAlphaInfo::NoneSkipLast.0;
    let data = pixels.as_mut_ptr().cast::<c_void>();
    // SAFETY: the buffer has this size and lives longer than the context
    let context = unsafe { CGBitmapContextCreate(data, columns, rows, 8, columns * 4, Some(&colors), format) };
    // SAFETY: it was just created, nobody else releases it
    let context = unsafe { CFRetained::from_raw(context.context("Unable to create an image")?) };
    let size = CGSize { width: width.into(), height: height.into() };
    CGContext::draw_image(Some(&context), CGRect { origin: CGPoint { x: 0.0, y: 0.0 }, size }, Some(image));
    drop(context);
    Image::from_pixels(width as u32, height as u32, &pixels, |pixel| [pixel[0], pixel[1], pixel[2]])
}
