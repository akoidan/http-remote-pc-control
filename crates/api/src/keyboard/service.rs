use anyhow::Result;
use tracing::info;

use crate::error::ApiError;
use crate::keyboard::dto::{Key, KeyPressRequest, SetKeyboardLayoutRequest, TypeTextRequest};
use crate::run::run;
use crate::{NativeThread, Random, sleep};

/// After every key.
const PAUSE: f64 = 100.0;

#[derive(Clone)]
pub struct KeyboardService {
    native: NativeThread,
    random: Random,
}

impl KeyboardService {
    pub fn new(native: NativeThread, random: Random) -> Self {
        Self { native, random }
    }

    pub async fn type_text(&self, body: TypeTextRequest) -> Result<(), ApiError> {
        run("typeText", (&body,), async {
            info!("Type: \x1b[35m{}", body.text);
            if body.key_delay == 0.0 {
                return self.type_string(body.text.clone()).await;
            }
            for character in body.text.chars() {
                // before the key: the shortcut that started it may still be pressed on this PC
                sleep(self.with_deviation(body.key_delay, body.key_delay_deviation)).await;
                self.type_string(character.into()).await?;
            }
            Ok(())
        })
        .await
    }

    pub async fn set_layout(&self, body: SetKeyboardLayoutRequest) -> Result<(), ApiError> {
        let layout = body.layout.as_str();
        run("setLayout", (&body,), self.native.run(move |native| native.set_keyboard_layout(layout))).await
    }

    pub async fn key_press(&self, body: KeyPressRequest) -> Result<(), ApiError> {
        run("keyPress", (&body,), async {
            let hold_keys = body.hold_keys.as_deref().unwrap_or_default();
            let mut held = Vec::new();
            let result = self.press(&body, hold_keys, &mut held).await;
            // also if something failed, otherwise they would stay pressed
            for key in held {
                info!("ReleaseKey: \x1b[35m{}", key.as_str());
                self.key_toggle(key, false).await?;
                sleep(PAUSE).await;
            }
            result
        })
        .await
    }

    async fn press(&self, body: &KeyPressRequest, hold_keys: &[Key], held: &mut Vec<Key>) -> Result<()> {
        for &key in hold_keys {
            info!("HoldKey: \x1b[35m{}", key.as_str());
            self.key_toggle(key, true).await?;
            held.push(key);
            sleep(PAUSE).await;
        }
        for &key in &body.keys {
            info!("KeyPress: \x1b[35m{}", key.as_str());
            if let Some(duration) = body.duration {
                self.key_toggle(key, true).await?;
                sleep(duration).await;
                self.key_toggle(key, false).await?;
            } else {
                self.native.run(move |native| native.key_tap(key.as_str())).await?;
            }
            sleep(PAUSE).await;
        }
        Ok(())
    }

    async fn key_toggle(&self, key: Key, down: bool) -> Result<()> {
        self.native.run(move |native| native.key_toggle(key.as_str(), down)).await
    }

    async fn type_string(&self, text: String) -> Result<()> {
        self.native.run(move |native| native.type_string(&text)).await
    }

    /// Between `value - value * deviation` and `value + value * deviation`.
    fn with_deviation(&self, value: f64, deviation: Option<f64>) -> f64 {
        deviation.map_or(value, |deviation| (value * (1.0 + (2.0 * (self.random)() - 1.0) * deviation)).round())
    }
}
