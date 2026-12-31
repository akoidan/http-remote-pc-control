use garde::Validate;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::one_of::one_of;

one_of!(
    /** A key to be sent. */
    Key,
    [
        "a",
        "b",
        "c",
        "d",
        "e",
        "f",
        "g",
        "h",
        "i",
        "j",
        "k",
        "l",
        "m",
        "n",
        "o",
        "p",
        "q",
        "r",
        "s",
        "t",
        "u",
        "v",
        "w",
        "x",
        "y",
        "z",
        "0",
        "1",
        "2",
        "3",
        "4",
        "5",
        "6",
        "7",
        "8",
        "9",
        "f1",
        "f2",
        "f3",
        "f4",
        "f5",
        "f6",
        "f7",
        "f8",
        "f9",
        "f10",
        "f11",
        "f12",
        "f13",
        "f14",
        "f15",
        "f16",
        "f17",
        "f18",
        "f19",
        "f20",
        "f21",
        "f22",
        "f23",
        "f24",
        "backspace",
        "delete",
        "return",
        "enter",
        "tab",
        "escape",
        "space",
        "insert",
        "print_screen",
        "home",
        "end",
        "page_up",
        "page_down",
        "up",
        "down",
        "left",
        "right",
        "caps_lock",
        "num_lock",
        "scroll_lock",
        "add",
        "subtract",
        "multiply",
        "divide",
        "clear",
        "numpad_0",
        "numpad_1",
        "numpad_2",
        "numpad_3",
        "numpad_4",
        "numpad_5",
        "numpad_6",
        "numpad_7",
        "numpad_8",
        "numpad_9",
        "numpad_decimal",
        ",",
        ".",
        "/",
        ";",
        "'",
        "[",
        "]",
        "\\",
        "-",
        "=",
        "`",
        "audio_mute",
        "audio_vol_down",
        "audio_vol_up",
        "audio_play",
        "audio_stop",
        "audio_pause",
        "audio_prev",
        "audio_next",
        "audio_rewind",
        "audio_forward",
        "audio_repeat",
        "audio_random",
        "lights_mon_up",
        "lights_mon_down",
        "lights_kbd_toggle",
        "lights_kbd_up",
        "lights_kbd_down",
        "menu",
        "pause",
        "control",
        "right_control",
        "alt",
        "right_alt",
        "shift",
        "right_shift",
        "meta",
        "right_meta",
        "win",
        "right_win",
        "cmd",
        "right_cmd",
        "fn",
    ]
);

one_of!(
    /** Keyboard layout */
    KeyboardLayout,
    [
        "us", "en", "gb", "au", "nz", "ie", "za", "de", "at", "ch", "li", "fr", "be", "lu", "mc", "es", "mx", "cl",
        "ve", "pe", "ec", "uy", "py", "bo", "it", "sm", "va", "pt", "nl", "sr", "no", "dk", "fi", "is", "pl", "cz",
        "sk", "hu", "hr", "ba", "rs", "me", "mk", "bg", "ro", "md", "ee", "lv", "lt", "mt", "tr", "az", "ru", "by",
        "ua", "kz", "kg", "tj", "uz", "tm", "mn", "gr", "ar", "ae", "bh", "dz", "eg", "iq", "jo", "kw", "ly", "ma",
        "om", "qa", "sa", "sy", "tn", "ye", "fa", "ir", "ur", "pk", "il", "he", "cn", "zh", "tw", "hk", "mo", "jp",
        "ja", "kr", "ko", "th", "vn", "vi", "kh", "km", "lo", "my", "ms", "id", "ph", "tl", "sg", "bn", "bd", "hi",
        "in", "ta", "te", "ml", "kn", "gu", "or", "pa", "as", "ne", "si", "lk", "mm", "am", "et", "sw", "ke", "tz",
        "zu", "xh", "af", "ha", "ng", "sn", "bf", "ci", "gn", "td", "cf", "cm", "cg", "cd", "mg", "dj", "eo", "la",
        "eu", "ca", "gl", "cy", "ga", "gd", "br", "oc", "co", "sc", "fur", "rm", "lb", "fo", "kl", "se", "smj", "sma",
        "smn", "sms",
    ]
);

#[derive(Debug, Deserialize, Serialize, Validate, JsonSchema)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
#[schemars(rename = "KeyPressRequestDto")]
pub struct KeyPressRequest {
    #[garde(length(min = 1))]
    pub keys: Vec<Key>,
    /// Duration of key beeing presssed
    // without it the key is only tapped, the default was always only in the docs
    #[garde(range(min = 50.0))]
    #[schemars(extend("default" = 50))]
    pub duration: Option<f64>,
    #[garde(skip)]
    pub hold_keys: Option<Vec<Key>>,
}

#[derive(Debug, Deserialize, Serialize, Validate, JsonSchema)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
#[schemars(rename = "TypeTextRequestDto")]
pub struct TypeTextRequest {
    #[garde(skip)]
    pub text: String,
    /// A delay between keystrokes in milliseconds. By default type as fast as possible
    #[garde(skip)]
    #[serde(default)]
    pub key_delay: f64,
    /// Deviation for randomness of delay. Final delay = delay ± (delay * deviation). E.g if keyDelay = 100 and deviation = 0.2. Then value would be 80-120ms
    #[garde(range(min = 0.0, max = 1.0), custom(not_zero))]
    #[schemars(extend("default" = 0))]
    pub key_delay_deviation: Option<f64>,
}

/// The API never accepted a 0 here, although it's the documented default.
fn not_zero(value: &Option<f64>, _: &()) -> garde::Result {
    if *value == Some(0.0) { Err(garde::Error::new("must be greater than 0")) } else { Ok(()) }
}

/// Request to change keyboard layout
#[derive(Debug, Deserialize, Serialize, Validate, JsonSchema)]
#[serde(deny_unknown_fields)]
#[schemars(rename = "SetKeyboardLayoutRequestDto")]
pub struct SetKeyboardLayoutRequest {
    #[garde(skip)]
    pub layout: KeyboardLayout,
}
