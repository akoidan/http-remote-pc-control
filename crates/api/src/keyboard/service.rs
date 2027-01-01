use std::sync::Arc;

use anyhow::Result;
use tokio::sync::RwLock;
use tracing::info;

use crate::error::ApiError;
use crate::keyboard::dto::{Key, KeyPressRequest, SetKeyboardLayoutRequest, TypeTextRequest};
use crate::run::run;
use crate::{NativeThread, Random, sleep};

// Milliseconds, like a person who plays games. Games read the keyboard once per frame, which is 33 ms with 30 FPS:
// shorter presses and pauses could be missed.
/// How long a key is down if the request doesn't say it.
const DURATION: f64 = 50.0;
/// Before the first key if others are held, and after every key.
const PAUSE: f64 = 40.0;
/// Between held keys, they go down and up almost together.
const HOLD_PAUSE: f64 = 10.0;

#[derive(Clone)]
pub struct KeyboardService {
    native: NativeThread,
    random: Random,
    /// Written while keys are held, read by everything else that presses keys: otherwise a key of another request
    /// would become e.g. Alt + key. They wait in the order they came.
    held: Arc<RwLock<()>>,
}

impl KeyboardService {
    pub fn new(native: NativeThread, random: Random) -> Self {
        Self { native, random, held: Arc::default() }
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
            let (_alone, _shared);
            if hold_keys.is_empty() {
                _shared = self.held.read().await;
            } else {
                _alone = self.held.write().await;
            }
            let mut held = Vec::new();
            let result = self.press(&body, hold_keys, &mut held).await;
            // also if something failed, otherwise they would stay pressed
            for key in held {
                info!("ReleaseKey: \x1b[35m{}", key.as_str());
                self.key_toggle(key, false).await?;
                sleep(HOLD_PAUSE).await;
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
            // the last one has to be noticed before the key
            sleep(if held.len() == hold_keys.len() { PAUSE } else { HOLD_PAUSE }).await;
        }
        for &key in &body.keys {
            info!("KeyPress: \x1b[35m{}", key.as_str());
            self.key_toggle(key, true).await?;
            sleep(body.duration.unwrap_or(DURATION)).await;
            self.key_toggle(key, false).await?;
            sleep(PAUSE).await;
        }
        Ok(())
    }

    async fn key_toggle(&self, key: Key, down: bool) -> Result<()> {
        self.native.run(move |native| native.key_toggle(key.as_str(), down)).await
    }

    /// Waits for held keys every time, so a long text with delays doesn't block shortcuts until its end.
    async fn type_string(&self, text: String) -> Result<()> {
        let _shared = self.held.read().await;
        self.native.run(move |native| native.type_string(&text)).await
    }

    /// Between `value - value * deviation` and `value + value * deviation`.
    fn with_deviation(&self, value: f64, deviation: Option<f64>) -> f64 {
        deviation.map_or(value, |deviation| (value * (1.0 + (2.0 * (self.random)() - 1.0) * deviation)).round())
    }
}
