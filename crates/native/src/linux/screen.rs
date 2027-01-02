use anyhow::{Context, Result, ensure};
use x11rb::connection::Connection;
use x11rb::protocol::xproto::{ConnectionExt as _, ImageFormat, ImageOrder, MapState};

use super::module::Linux;
use crate::{Bounds, ClipboardNative, Image, ScreenNative, WindowNative};

impl ClipboardNative for Linux {}

impl ScreenNative for Linux {
    fn capture_screen(&self, area: Bounds) -> Result<Image> {
        let Bounds { x, y, width, height } = area;
        let all_colors = u32::MAX;
        let (format, root) = (ImageFormat::Z_PIXMAP, self.root());
        let image = self.connection.get_image(
            format,
            root,
            x.try_into()?,
            y.try_into()?,
            width.try_into()?,
            height.try_into()?,
            all_colors,
        );
        let image = image?.reply().context("The X server doesn't allow to read the screen")?;
        let setup = self.connection.setup();
        let bits = setup.pixmap_formats.iter().find(|format| format.depth == image.depth);
        ensure!(
            image.depth >= 24 && bits.is_some_and(|format| format.bits_per_pixel == 32),
            "Screens with {} bits for colors aren't supported",
            image.depth
        );
        let first_is_blue = setup.image_byte_order == ImageOrder::LSB_FIRST;
        Image::from_pixels(width as u32, height as u32, &image.data, |pixel| {
            if first_is_blue { [pixel[2], pixel[1], pixel[0]] } else { [pixel[1], pixel[2], pixel[3]] }
        })
    }

    /// As it's on the screen: X11 has no content for parts that are covered.
    fn capture_window(&self, wid: i64) -> Result<Image> {
        let window = self.find_window(wid)?;
        let state = self.connection.get_window_attributes(window)?.reply()?.map_state;
        ensure!(state == MapState::VIEWABLE, "The window is minimized or hidden, there is nothing to see");
        let bounds = self.get_window_info(wid)?.bounds;
        let screen = self.screen();
        let (x, y) = (bounds.x.max(0), bounds.y.max(0));
        let right = (bounds.x + bounds.width).min(screen.width_in_pixels.into());
        let bottom = (bounds.y + bounds.height).min(screen.height_in_pixels.into());
        ensure!(right > x && bottom > y, "The window is outside of the screen");
        let visible = self.capture_screen(Bounds { x, y, width: right - x, height: bottom - y })?;
        Ok(visible.place(x - bounds.x, y - bounds.y, bounds.width as u32, bounds.height as u32))
    }
}
