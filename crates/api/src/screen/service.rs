use anyhow::{Result, ensure};
use native::{Bounds, Image, NativeModule};
use png::{BitDepth, ColorType, Compression, Encoder};

use crate::NativeThread;
use crate::error::ApiError;
use crate::run::{Unlogged, run};
use crate::screen::dto::ScreenshotQuery;

#[derive(Clone)]
pub struct ScreenService {
    native: NativeThread,
}

impl ScreenService {
    pub fn new(native: NativeThread) -> Self {
        Self { native }
    }

    pub async fn take_screenshot(&self, query: ScreenshotQuery) -> Result<Vec<u8>, ApiError> {
        let args = [query.clone()];
        let work = async {
            let image = self.native.run(move |native| capture(native, &query)).await?;
            let size = format!("{}x{}", image.width, image.height);
            // takes longer than reading the screen, and key presses shouldn't wait
            let png = tokio::task::spawn_blocking(move || encode(&image)).await??;
            Ok(Unlogged { shown: format!("{size}, {} bytes", png.len()), value: png })
        };
        Ok(run("takeScreenshot", args, work).await?.value)
    }
}

fn capture(native: &dyn NativeModule, query: &ScreenshotQuery) -> Result<Image> {
    if let Some(wid) = query.wid {
        ensure!(query.mid.is_none(), "use mid or wid, not both");
        let image = native.capture_window(wid)?;
        let area = area(query, image.width as i32, image.height as i32)?;
        return Ok(image.crop(area));
    }
    let mid = query.mid.map_or_else(|| native.get_main_monitor(), Ok)?;
    let monitor = native.get_monitor_info(mid)?.bounds;
    let area = area(query, monitor.width, monitor.height)?;
    native.capture_screen(Bounds { x: monitor.x + area.x, y: monitor.y + area.y, ..area })
}

/// Inside of a monitor or a window with this size.
fn area(query: &ScreenshotQuery, width: i32, height: i32) -> Result<Bounds> {
    let (x, y) = (query.x.unwrap_or(0), query.y.unwrap_or(0));
    let area = Bounds { x, y, width: query.width.unwrap_or(width - x), height: query.height.unwrap_or(height - y) };
    let fits = |start: i32, length: i32, full: i32| length > 0 && i64::from(start) + i64::from(length) <= full.into();
    ensure!(
        fits(x, area.width, width) && fits(y, area.height, height),
        "the area isn't inside of the image, which is {width}x{height}"
    );
    Ok(area)
}

fn encode(image: &Image) -> Result<Vec<u8>> {
    let mut file = Vec::new();
    let mut encoder = Encoder::new(&mut file, image.width, image.height);
    encoder.set_color(ColorType::Rgb);
    encoder.set_depth(BitDepth::Eight);
    encoder.set_compression(Compression::Fast);
    let mut writer = encoder.write_header()?;
    writer.write_image_data(&image.rgb)?;
    writer.finish()?;
    Ok(file)
}
