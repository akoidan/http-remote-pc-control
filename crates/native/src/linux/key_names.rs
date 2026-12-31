/// Numbers from X11/keysymdef.h and X11/XF86keysym.h.
pub fn keysym(name: &str) -> Option<u32> {
    Some(match name {
        "backspace" => 0xff08,
        "delete" => 0xffff,
        "return" => 0xff0d,
        "tab" => 0xff09,
        "escape" => 0xff1b,
        "up" => 0xff52,
        "down" => 0xff54,
        "right" => 0xff53,
        "left" => 0xff51,
        "home" => 0xff50,
        "end" => 0xff57,
        "page_up" => 0xff55,
        "page_down" => 0xff56,
        "meta" => 0xffeb,
        "right_meta" => 0xffec,
        "win" => 0xffeb,
        "right_win" => 0xffec,
        "alt" => 0xffe9,
        "right_alt" => 0xffea,
        "pause" => 0xff13,
        "control" => 0xffe3,
        "right_control" => 0xffe4,
        "shift" => 0xffe1,
        "right_shift" => 0xffe2,
        "caps_lock" => 0xffe5,
        "num_lock" => 0xff7f,
        "scroll_lock" => 0xff14,
        "space" => 0x20,
        "insert" => 0xff63,
        "print_screen" => 0xff61,
        "add" => 0xffab,
        "subtract" => 0xffad,
        "multiply" => 0xffaa,
        "divide" => 0xffaf,
        "enter" => 0xff8d,
        "clear" => 0xff0b,
        "numpad_decimal" => 0xffae,
        "audio_mute" => 0x1008_ff12,
        "audio_vol_down" => 0x1008_ff11,
        "audio_vol_up" => 0x1008_ff13,
        "audio_play" => 0x1008_ff14,
        "audio_stop" => 0x1008_ff15,
        "audio_pause" => 0x1008_ff31,
        "audio_prev" => 0x1008_ff16,
        "audio_next" => 0x1008_ff17,
        "audio_rewind" => 0x1008_ff3e,
        "audio_forward" => 0x1008_ff97,
        "audio_repeat" => 0x1008_ff98,
        "audio_random" => 0x1008_ff99,
        "lights_mon_up" => 0x1008_ff02,
        "lights_mon_down" => 0x1008_ff03,
        "lights_kbd_toggle" => 0x1008_ff04,
        "lights_kbd_up" => 0x1008_ff05,
        "lights_kbd_down" => 0x1008_ff06,
        _ => return plain_keysym(name),
    })
}

/// Letters, digits and punctuation have their ASCII code. Then there are F1..F24 and digits of the numpad.
fn plain_keysym(name: &str) -> Option<u32> {
    if let [symbol] = name.as_bytes() {
        return symbol.is_ascii_graphic().then(|| symbol.to_ascii_lowercase().into());
    }
    if let Some(digit) = name.strip_prefix("numpad_") {
        return digit.parse::<u32>().ok().filter(|d| *d <= 9).map(|d| 0xffb0 + d);
    }
    let number = name.strip_prefix('f')?.parse::<u32>().ok()?;
    (1..=24).contains(&number).then(|| 0xffbe + number - 1)
}
