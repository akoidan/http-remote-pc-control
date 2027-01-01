use std::cell::{Cell, RefCell};
use std::collections::HashMap;

use anyhow::{Context, Result};
use objc2_core_foundation::CFRetained;
use objc2_core_graphics::{CGEventSource, CGEventSourceStateID};

use super::mouse::Click;
use crate::{Bounds, MouseButton, NativeModule};

/// macOS doesn't add held keys and buttons to new events, so they are remembered here.
pub struct Mac {
    pub source: CFRetained<CGEventSource>,
    /// Flags of held modifiers.
    pub held_modifiers: Cell<u64>,
    pub held_button: Cell<Option<MouseButton>>,
    pub last_click: Cell<Option<Click>>,
    /// Bounds of windows before they were maximized.
    pub before_maximize: RefCell<HashMap<i64, Bounds>>,
}

pub fn create() -> Result<Box<dyn NativeModule>> {
    let source = CGEventSource::new(CGEventSourceStateID::HIDSystemState).context("Couldn't connect to the screen")?;
    // otherwise the real keyboard and mouse stop for a moment after every event
    CGEventSource::set_local_events_suppression_interval(Some(&source), 0.0);
    Ok(Box::new(Mac {
        source,
        held_modifiers: Cell::default(),
        held_button: Cell::default(),
        last_click: Cell::default(),
        before_maximize: RefCell::default(),
    }))
}
