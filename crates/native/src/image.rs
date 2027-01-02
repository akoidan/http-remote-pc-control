use anyhow::{Result, ensure};

use crate::Bounds;

/// Three bytes for every pixel: red, green and blue.
#[derive(Clone, Debug, PartialEq)]
pub struct Image {
    pub width: u32,
    pub height: u32,
    pub rgb: Vec<u8>,
}

impl Image {
    /// `color` takes the three colors from the 4 bytes of a pixel.
    pub fn from_pixels(width: u32, height: u32, pixels: &[u8], color: impl Fn(&[u8; 4]) -> [u8; 3]) -> Result<Self> {
        let size = width as usize * height as usize * 4;
        ensure!(size > 0 && pixels.len() >= size, "The system returned an image with a wrong size");
        Ok(Self { width, height, rgb: pixels[..size].as_chunks().0.iter().flat_map(color).collect() })
    }

    /// Puts the image on a black one. What doesn't fit is cut off.
    pub fn place(&self, x: i32, y: i32, width: u32, height: u32) -> Self {
        let mut rgb = vec![0; width as usize * height as usize * 3];
        let (x, y) = (i64::from(x), i64::from(y));
        let left = x.clamp(0, width.into());
        let right = (x + i64::from(self.width)).clamp(left, width.into());
        let length = (right - left) as usize * 3;
        for row in y.clamp(0, height.into())..(y + i64::from(self.height)).clamp(0, height.into()) {
            let from = ((row - y) * i64::from(self.width) + left - x) as usize * 3;
            let to = (row * i64::from(width) + left) as usize * 3;
            rgb[to..to + length].copy_from_slice(&self.rgb[from..from + length]);
        }
        Self { width, height, rgb }
    }

    /// `area` is inside of the image.
    pub fn crop(&self, area: Bounds) -> Self {
        self.place(-area.x, -area.y, area.width as u32, area.height as u32)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every pixel has its number as red.
    fn image(width: u32, reds: &[u8]) -> Image {
        let rgb = reds.iter().flat_map(|&red| [red, 0, 0]).collect();
        Image { width, height: reds.len() as u32 / width, rgb }
    }

    #[test]
    fn images_are_cut_and_moved() {
        let original = image(3, &[1, 2, 3, 4, 5, 6, 7, 8, 9]);
        assert_eq!(original.crop(Bounds { x: 1, y: 1, width: 2, height: 2 }), image(2, &[5, 6, 8, 9]));
        assert_eq!(original.place(-1, 2, 3, 4), image(3, &[0, 0, 0, 0, 0, 0, 2, 3, 0, 5, 6, 0]));
        assert_eq!(original.place(2, -2, 3, 2), image(3, &[0, 0, 7, 0, 0, 0]));
        assert_eq!(original.place(9, 9, 2, 1), image(2, &[0, 0]));
    }

    #[test]
    fn colors_are_taken_from_pixels() {
        let image = Image::from_pixels(1, 2, &[1, 2, 3, 0, 4, 5, 6, 0, 99], |p| [p[2], p[1], p[0]]).unwrap();
        assert_eq!(image.rgb, [3, 2, 1, 6, 5, 4]);
        assert!(Image::from_pixels(2, 2, &[0; 5], |_| [0; 3]).is_err());
    }
}
