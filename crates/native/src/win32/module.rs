use anyhow::Result;

use crate::NativeModule;

/// All its calls have to be made on one thread.
pub struct Win32;

pub fn create() -> Result<Box<dyn NativeModule>> {
    Ok(Box::new(Win32))
}
