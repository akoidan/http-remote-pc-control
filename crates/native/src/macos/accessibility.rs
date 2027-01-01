//! Windows of other apps.

use std::ffi::c_void;
use std::ptr::NonNull;

use anyhow::{Result, bail, ensure};
use objc2_application_services::{AXError, AXUIElement, AXValue, AXValueType};
use objc2_core_foundation::{CFArray, CFBoolean, CFRetained, CFString, CFType, CGPoint, CGRect, CGSize, Type};

unsafe extern "C" {
    /// Apple doesn't document it, but there's no other way to get the id of a window.
    fn _AXUIElementGetWindow(element: &AXUIElement, id: *mut u32) -> AXError;
}

/// An app or a window.
#[derive(Clone)]
pub struct Element(CFRetained<AXUIElement>);

impl Element {
    pub fn of_process(pid: i32) -> Self {
        // SAFETY: a process that doesn't exist only leads to errors
        let element = unsafe { AXUIElement::new_application(pid) };
        // in seconds, otherwise an app that hangs would block all requests longer
        unsafe { element.set_messaging_timeout(1.0) };
        Self(element)
    }

    pub fn of_system() -> Self {
        Self(unsafe { AXUIElement::new_system_wide() })
    }

    pub fn pid(&self) -> Option<i32> {
        let mut pid = 0;
        (unsafe { self.0.pid(NonNull::from(&mut pid)) } == AXError::Success).then_some(pid)
    }

    pub fn window_id(&self) -> Option<i64> {
        let mut id = 0;
        (unsafe { _AXUIElementGetWindow(&self.0, &raw mut id) } == AXError::Success).then(|| id.into())
    }

    fn get(&self, attribute: &str) -> Option<CFRetained<CFType>> {
        let mut value = std::ptr::null();
        let error = unsafe { self.0.copy_attribute_value(&CFString::from_str(attribute), NonNull::from(&mut value)) };
        let value = NonNull::new(value.cast_mut()).filter(|_| error == AXError::Success)?;
        // SAFETY: the value belongs to us
        Some(unsafe { CFRetained::from_raw(value) })
    }

    pub fn child(&self, attribute: &str) -> Option<Self> {
        self.get(attribute)?.downcast().ok().map(Self)
    }

    pub fn windows(&self) -> Vec<Self> {
        let Some(windows) = self.get("AXWindows").and_then(|windows| windows.downcast::<CFArray>().ok()) else {
            return Vec::new();
        };
        // SAFETY: lists contain objects
        let windows = unsafe { CFRetained::cast_unchecked::<CFArray<CFType>>(windows) };
        windows.iter().filter_map(|window| window.downcast().ok().map(Self)).collect()
    }

    pub fn text(&self, attribute: &str) -> Option<String> {
        Some(self.get(attribute)?.downcast::<CFString>().ok()?.to_string())
    }

    pub fn is(&self, attribute: &str) -> bool {
        self.get(attribute).and_then(|value| value.downcast::<CFBoolean>().ok()).is_some_and(|value| value.as_bool())
    }

    pub fn bounds(&self) -> Option<CGRect> {
        let (mut origin, mut size) = (CGPoint::ZERO, CGSize::ZERO);
        let position = self.get("AXPosition")?.downcast::<AXValue>().ok()?;
        let dimensions = self.get("AXSize")?.downcast::<AXValue>().ok()?;
        // SAFETY: the types fit, otherwise it returns false
        let found = unsafe {
            position.value(AXValueType::CGPoint, NonNull::from(&mut origin).cast())
                && dimensions.value(AXValueType::CGSize, NonNull::from(&mut size).cast())
        };
        found.then_some(CGRect { origin, size })
    }

    pub fn set(&self, attribute: &str, value: bool) -> Result<()> {
        self.set_value(attribute, CFBoolean::new(value))
    }

    pub fn set_position(&self, mut position: CGPoint) -> Result<()> {
        self.set_struct("AXPosition", AXValueType::CGPoint, NonNull::from(&mut position).cast())
    }

    pub fn set_size(&self, mut size: CGSize) -> Result<()> {
        self.set_struct("AXSize", AXValueType::CGSize, NonNull::from(&mut size).cast())
    }

    /// `value` has to be of the type `kind`.
    fn set_struct(&self, attribute: &str, kind: AXValueType, value: NonNull<c_void>) -> Result<()> {
        let Some(value) = (unsafe { AXValue::new(kind, value) }) else { bail!("Unable to create {attribute}") };
        self.set_value(attribute, &value)
    }

    fn set_value(&self, attribute: &str, value: &CFType) -> Result<()> {
        let error = unsafe { self.0.set_attribute_value(&CFString::from_str(attribute), value.retain().as_ref()) };
        ensure!(error == AXError::Success, "Unable to change {attribute} of this window, error {}", error.0);
        Ok(())
    }

    pub fn raise(&self) -> Result<()> {
        let error = unsafe { self.0.perform_action(&CFString::from_str("AXRaise")) };
        ensure!(error == AXError::Success, "Unable to raise this window, error {}", error.0);
        Ok(())
    }
}
