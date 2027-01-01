pub enum Key {
    /// Code and flags that a real keyboard adds.
    Normal(u16, u64),
    /// Code and flags while it's held.
    Modifier(u16, u64),
    /// Volume, music and brightness.
    Media(u8),
}

pub const SHIFT: u64 = 1 << 17;
pub const CONTROL: u64 = 1 << 18;
pub const OPTION: u64 = 1 << 19;
pub const COMMAND: u64 = 1 << 20;
const NUMPAD: u64 = 1 << 21;
/// Without it global hotkeys don't react to F-keys.
pub const FN: u64 = 1 << 23;

/// Codes are from `HIToolbox/Events.h`. They mean places on a US keyboard, so they are the same with every layout.
/// The lowest bits of modifiers are from `IOLLEvent.h`, they tell left from right. Media keys are from `ev_keymap.h`.
#[rustfmt::skip]
pub fn find_key(name: &str) -> Option<Key> {
    use Key::{Media, Modifier, Normal};
    let plain = match name {
        "a" => 0x00, "s" => 0x01, "d" => 0x02, "f" => 0x03, "h" => 0x04, "g" => 0x05, "z" => 0x06, "x" => 0x07,
        "c" => 0x08, "v" => 0x09, "b" => 0x0b, "q" => 0x0c, "w" => 0x0d, "e" => 0x0e, "r" => 0x0f, "y" => 0x10,
        "t" => 0x11, "o" => 0x1f, "u" => 0x20, "i" => 0x22, "p" => 0x23, "l" => 0x25, "j" => 0x26, "k" => 0x28,
        "n" => 0x2d, "m" => 0x2e,
        "1" => 0x12, "2" => 0x13, "3" => 0x14, "4" => 0x15, "5" => 0x17, "6" => 0x16, "7" => 0x1a, "8" => 0x1c,
        "9" => 0x19, "0" => 0x1d,
        "=" => 0x18, "-" => 0x1b, "]" => 0x1e, "[" => 0x21, "'" => 0x27, ";" => 0x29, "\\" => 0x2a, "," => 0x2b,
        "/" => 0x2c, "." => 0x2f, "`" => 0x32,
        "return" => 0x24, "tab" => 0x30, "space" => 0x31, "backspace" => 0x33, "escape" => 0x35,
        _ => return Some(match name {
            "f1" => Normal(0x7a, FN), "f2" => Normal(0x78, FN), "f3" => Normal(0x63, FN), "f4" => Normal(0x76, FN),
            "f5" => Normal(0x60, FN), "f6" => Normal(0x61, FN), "f7" => Normal(0x62, FN), "f8" => Normal(0x64, FN),
            "f9" => Normal(0x65, FN), "f10" => Normal(0x6d, FN), "f11" => Normal(0x67, FN),
            "f12" => Normal(0x6f, FN), "f13" => Normal(0x69, FN), "f14" => Normal(0x6b, FN),
            "f15" => Normal(0x71, FN), "f16" => Normal(0x6a, FN), "f17" => Normal(0x40, FN),
            "f18" => Normal(0x4f, FN), "f19" => Normal(0x50, FN), "f20" => Normal(0x5a, FN),
            "delete" => Normal(0x75, FN), "home" => Normal(0x73, FN), "end" => Normal(0x77, FN),
            "page_up" => Normal(0x74, FN), "page_down" => Normal(0x79, FN), "menu" => Normal(0x6e, FN),
            "left" => Normal(0x7b, FN | NUMPAD), "right" => Normal(0x7c, FN | NUMPAD),
            "down" => Normal(0x7d, FN | NUMPAD), "up" => Normal(0x7e, FN | NUMPAD),
            "numpad_decimal" => Normal(0x41, NUMPAD), "multiply" => Normal(0x43, NUMPAD),
            "add" => Normal(0x45, NUMPAD), "clear" => Normal(0x47, NUMPAD), "divide" => Normal(0x4b, NUMPAD),
            "enter" => Normal(0x4c, NUMPAD), "subtract" => Normal(0x4e, NUMPAD),
            "numpad_0" => Normal(0x52, NUMPAD), "numpad_1" => Normal(0x53, NUMPAD),
            "numpad_2" => Normal(0x54, NUMPAD), "numpad_3" => Normal(0x55, NUMPAD),
            "numpad_4" => Normal(0x56, NUMPAD), "numpad_5" => Normal(0x57, NUMPAD),
            "numpad_6" => Normal(0x58, NUMPAD), "numpad_7" => Normal(0x59, NUMPAD),
            "numpad_8" => Normal(0x5b, NUMPAD), "numpad_9" => Normal(0x5c, NUMPAD),
            "control" => Modifier(0x3b, CONTROL | 0x1), "right_control" => Modifier(0x3e, CONTROL | 0x2000),
            "shift" => Modifier(0x38, SHIFT | 0x2), "right_shift" => Modifier(0x3c, SHIFT | 0x4),
            "cmd" | "meta" | "win" => Modifier(0x37, COMMAND | 0x8),
            "right_cmd" | "right_meta" | "right_win" => Modifier(0x36, COMMAND | 0x10),
            "alt" => Modifier(0x3a, OPTION | 0x20), "right_alt" => Modifier(0x3d, OPTION | 0x40),
            "fn" => Modifier(0x3f, FN),
            "audio_vol_up" => Media(0), "audio_vol_down" => Media(1), "audio_mute" => Media(7),
            "audio_play" | "audio_pause" => Media(16), "audio_next" => Media(17), "audio_prev" => Media(18),
            "audio_forward" => Media(19), "audio_rewind" => Media(20),
            "lights_mon_up" => Media(2), "lights_mon_down" => Media(3),
            "lights_kbd_up" => Media(21), "lights_kbd_down" => Media(22), "lights_kbd_toggle" => Media(23),
            _ => return None,
        }),
    };
    Some(Normal(plain, 0))
}
