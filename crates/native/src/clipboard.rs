use std::cell::RefCell;

use anyhow::{Context, Result};
use arboard::{Clipboard, Error};

thread_local! {
    /// On Linux the text is gone as soon as it's dropped. All calls come from one thread.
    static CLIPBOARD: RefCell<Option<Clipboard>> = const { RefCell::new(None) };
}

pub fn get() -> Result<String> {
    with_clipboard(|clipboard| match clipboard.get_text() {
        Err(Error::ContentNotAvailable) => Ok(String::new()),
        text => Ok(text.context("Unable to read the clipboard")?),
    })
}

pub fn set(text: &str) -> Result<()> {
    with_clipboard(|clipboard| clipboard.set_text(text).context("Unable to change the clipboard"))
}

fn with_clipboard<T>(work: impl FnOnce(&mut Clipboard) -> Result<T>) -> Result<T> {
    CLIPBOARD.with_borrow_mut(|clipboard| {
        let clipboard = match clipboard {
            Some(clipboard) => clipboard,
            None => clipboard.insert(Clipboard::new().context("Unable to open the clipboard")?),
        };
        work(clipboard)
    })
}
