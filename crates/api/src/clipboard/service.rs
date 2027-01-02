use crate::NativeThread;
use crate::clipboard::dto::ClipboardText;
use crate::error::ApiError;
use crate::run::{Unlogged, run};

#[derive(Clone)]
pub struct ClipboardService {
    native: NativeThread,
}

/// People copy their passwords, so the log only gets the length.
impl ClipboardService {
    pub fn new(native: NativeThread) -> Self {
        Self { native }
    }

    pub async fn get(&self) -> Result<ClipboardText, ApiError> {
        let work = async {
            let text = self.native.run(|native| native.get_clipboard()).await?;
            Ok(Unlogged { shown: shown(&text), value: ClipboardText { text } })
        };
        Ok(run("getClipboard", [(); 0], work).await?.value)
    }

    pub async fn set(&self, body: ClipboardText) -> Result<(), ApiError> {
        let args = [shown(&body.text)];
        run("setClipboard", args, self.native.run(move |native| native.set_clipboard(&body.text))).await
    }
}

fn shown(text: &str) -> String {
    format!("{} characters", text.chars().count())
}
