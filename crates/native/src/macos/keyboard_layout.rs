//! Carbon's functions for keyboard layouts, from `HIToolbox/TextInputSources.h` and `CarbonCore/UnicodeUtilities.h`.

use std::collections::HashMap;
use std::ffi::c_void;
use std::ptr::NonNull;

use anyhow::{Context, Result, ensure};
use dispatch2::run_on_main;
use objc2_core_foundation::{CFArray, CFBoolean, CFData, CFRetained, CFString, CFType, Type};

use super::key_names::{OPTION, SHIFT};
use super::layout_names::wanted;

#[link(name = "Carbon", kind = "framework")]
unsafe extern "C" {
    static kTISPropertyInputSourceID: &'static CFString;
    static kTISPropertyInputSourceLanguages: &'static CFString;
    static kTISPropertyInputSourceCategory: &'static CFString;
    static kTISCategoryKeyboardInputSource: &'static CFString;
    static kTISPropertyInputSourceIsSelectCapable: &'static CFString;
    static kTISPropertyUnicodeKeyLayoutData: &'static CFString;
    fn TISCreateInputSourceList(filter: *const c_void, all_installed: u8) -> Option<NonNull<CFArray>>;
    fn TISCopyCurrentKeyboardLayoutInputSource() -> Option<NonNull<CFType>>;
    fn TISGetInputSourceProperty(source: &CFType, key: &CFString) -> Option<NonNull<CFType>>;
    fn TISSelectInputSource(source: &CFType) -> i32;
    fn LMGetKbdType() -> u8;
    fn UCKeyTranslate(
        layout: *const u8,
        key: u16,
        action: u16,
        modifiers: u32,
        keyboard_type: u32,
        options: u32,
        dead_keys: *mut u32,
        max_length: usize,
        length: *mut usize,
        text: *mut u16,
    ) -> i32;
}

/// Something in the keyboard menu.
struct InputSource(CFRetained<CFType>);

impl InputSource {
    fn property(&self, name: &CFString) -> Option<CFRetained<CFType>> {
        // SAFETY: the source keeps the property, `retain` makes it live longer
        unsafe { TISGetInputSourceProperty(&self.0, name).map(|value| value.as_ref().retain()) }
    }

    /// `com.apple.keylayout.ABC` is `ABC`.
    fn name(&self) -> String {
        let id = self.property(unsafe { kTISPropertyInputSourceID }).and_then(|id| id.downcast::<CFString>().ok());
        let id = id.map(|id| id.to_string()).unwrap_or_default();
        id.rsplit('.').next().unwrap_or_default().to_owned()
    }

    /// The first one is the main one, like `uk` or `zh-Hans`.
    fn language(&self) -> String {
        let languages = self.property(unsafe { kTISPropertyInputSourceLanguages });
        let languages = languages.and_then(|languages| languages.downcast::<CFArray>().ok());
        // SAFETY: it's a list of strings
        let languages =
            languages.map(|languages| unsafe { CFRetained::cast_unchecked::<CFArray<CFString>>(languages) });
        languages.and_then(|languages| languages.get(0)).map(|language| language.to_string()).unwrap_or_default()
    }

    fn is_keyboard(&self) -> bool {
        // SAFETY: they are constants
        let (category, keyboard, selectable) = unsafe {
            (kTISPropertyInputSourceCategory, kTISCategoryKeyboardInputSource, kTISPropertyInputSourceIsSelectCapable)
        };
        let category = self.property(category).and_then(|category| category.downcast::<CFString>().ok());
        let selectable = self.property(selectable).and_then(|value| value.downcast::<CFBoolean>().ok());
        category.is_some_and(|category| &*category == keyboard) && selectable.is_some_and(|value| value.as_bool())
    }
}

/// Only the ones that are turned on in System Settings.
fn input_sources() -> Vec<InputSource> {
    // SAFETY: the list belongs to us, and contains input sources
    let list = unsafe {
        let Some(list) = TISCreateInputSourceList(std::ptr::null(), 0) else { return Vec::new() };
        CFRetained::cast_unchecked::<CFArray<CFType>>(CFRetained::from_raw(list))
    };
    list.iter().map(InputSource).filter(InputSource::is_keyboard).collect()
}

/// macOS stops the app if layouts are used on another thread.
pub fn activate(layout: &str) -> Result<()> {
    run_on_main(|_| activate_on_main(layout))
}

fn activate_on_main(layout: &str) -> Result<()> {
    let sources = input_sources();
    let found = sources.iter().map(|source| (source.name(), source.language())).collect::<Vec<_>>();
    let index = choose(layout, &found).with_context(|| {
        let available = found.iter().map(|(name, language)| format!("{language} ({name})")).collect::<Vec<_>>();
        format!("Layout '{layout}' not found. Available layouts: {}", available.join(", "))
    })?;
    let status = unsafe { TISSelectInputSource(&sources[index].0) };
    ensure!(status == 0, "TISSelectInputSource failed: {status}");
    Ok(())
}

/// Several layouts can have the same language, e.g. British and US. The name of the layout wins.
fn choose(layout: &str, sources: &[(String, String)]) -> Option<usize> {
    let (names, language) = wanted(layout);
    let by_name = names.iter().find_map(|name| sources.iter().position(|(source, _)| source.starts_with(name)));
    let is_wanted =
        |found: &str| found.strip_prefix(language).is_some_and(|rest| rest.is_empty() || rest.starts_with('-'));
    by_name.or_else(|| sources.iter().position(|(_, found)| is_wanted(found)))
}

/// Which key has to be pressed for a character.
pub struct KeyTable(HashMap<char, (u16, u64)>);

impl KeyTable {
    /// Empty for input methods like Chinese.
    pub fn of_active_layout() -> Self {
        run_on_main(|_| Self::read())
    }

    fn read() -> Self {
        let mut keys = HashMap::new();
        // SAFETY: the source belongs to us
        let source = unsafe { TISCopyCurrentKeyboardLayoutInputSource().map(|source| CFRetained::from_raw(source)) };
        let data = source.and_then(|source| InputSource(source).property(unsafe { kTISPropertyUnicodeKeyLayoutData }));
        let Some(data) = data.and_then(|data| data.downcast::<CFData>().ok()) else { return Self(keys) };
        // keys without modifiers come first, so they are preferred
        for modifiers in [0, SHIFT, OPTION, SHIFT | OPTION] {
            // after them is the numpad
            for code in 0..=0x32 {
                if let Some(character) = character_of(&data, code, modifiers) {
                    keys.entry(character).or_insert((code, modifiers));
                }
            }
        }
        Self(keys)
    }

    /// Code and modifiers.
    pub fn key_of(&self, character: char) -> Option<(u16, u64)> {
        self.0.get(&character).copied()
    }
}

/// Nothing for keys that wait for another one, like ´ before e.
fn character_of(layout: &CFData, code: u16, modifiers: u64) -> Option<char> {
    // the bits of Carbon, divided by 256
    let modifiers = if modifiers & SHIFT != 0 { 2 } else { 0 } | if modifiers & OPTION != 0 { 8 } else { 0 };
    let (mut dead_keys, mut length, mut text) = (0, 0, [0; 4]);
    // SAFETY: the data is a layout, and the other pointers are valid during the call
    let status = unsafe {
        let keyboard = LMGetKbdType().into();
        let (dead_keys, length) = (&raw mut dead_keys, &raw mut length);
        UCKeyTranslate(layout.byte_ptr(), code, 0, modifiers, keyboard, 0, dead_keys, 4, length, text.as_mut_ptr())
    };
    let mut characters = char::decode_utf16(text[..length.min(4)].iter().copied());
    let character = characters.next()?.ok()?;
    (status == 0 && characters.next().is_none() && !character.is_control()).then_some(character)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn chooses_layouts() {
        let sources = [("ABC", "en"), ("Ukrainian-PC", "uk"), ("British-PC", "en"), ("ITABC", "zh-Hans"), ("US", "en")];
        let sources = sources.map(|(name, language)| (name.to_owned(), language.to_owned()));
        let name = |layout| choose(layout, &sources).map(|index| sources[index].0.as_str());
        assert_eq!([name("us"), name("gb"), name("ua")], [Some("US"), Some("British-PC"), Some("Ukrainian-PC")]);
        assert_eq!([name("cn"), name("tw"), name("de")], [Some("ITABC"), None, None]);
        assert_eq!(choose("us", &sources[..1]), Some(0));
    }
}
