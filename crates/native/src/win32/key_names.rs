use windows::Win32::UI::Input::KeyboardAndMouse::*;

pub fn key_code(name: &str) -> Option<u32> {
    let virtual_key = match name {
        "numpad_decimal" => VK_DECIMAL,
        "enter" => VK_RETURN,
        "clear" => VK_CLEAR,
        "add" => VK_ADD,
        "subtract" => VK_SUBTRACT,
        "multiply" => VK_MULTIPLY,
        "divide" => VK_DIVIDE,
        "backspace" => VK_BACK,
        "delete" => VK_DELETE,
        "return" => VK_RETURN,
        "tab" => VK_TAB,
        "escape" => VK_ESCAPE,
        "up" => VK_UP,
        "down" => VK_DOWN,
        "right" => VK_RIGHT,
        "left" => VK_LEFT,
        "home" => VK_HOME,
        "end" => VK_END,
        "page_up" => VK_PRIOR,
        "page_down" => VK_NEXT,
        "," => VK_OEM_COMMA,
        "." => VK_OEM_PERIOD,
        "/" => VK_OEM_2,
        ";" => VK_OEM_1,
        "'" => VK_OEM_7,
        "[" => VK_OEM_4,
        "]" => VK_OEM_6,
        "\\" => VK_OEM_5,
        "-" => VK_OEM_MINUS,
        "=" => VK_OEM_PLUS,
        "`" => VK_OEM_3,
        "meta" => VK_LWIN,
        "right_meta" => VK_RWIN,
        "win" => VK_LWIN,
        "right_win" => VK_RWIN,
        "alt" => VK_LMENU,
        "right_alt" => VK_RMENU,
        "control" => VK_LCONTROL,
        "right_control" => VK_RCONTROL,
        "shift" => VK_LSHIFT,
        "right_shift" => VK_RSHIFT,
        "space" => VK_SPACE,
        "print_screen" => VK_SNAPSHOT,
        "insert" => VK_INSERT,
        "menu" => VK_APPS,
        "pause" => VK_PAUSE,
        "caps_lock" => VK_CAPITAL,
        "num_lock" => VK_NUMLOCK,
        "scroll_lock" => VK_SCROLL,
        "audio_mute" => VK_VOLUME_MUTE,
        "audio_vol_down" => VK_VOLUME_DOWN,
        "audio_vol_up" => VK_VOLUME_UP,
        "audio_play" => VK_MEDIA_PLAY_PAUSE,
        "audio_stop" => VK_MEDIA_STOP,
        "audio_pause" => VK_MEDIA_PLAY_PAUSE,
        "audio_prev" => VK_MEDIA_PREV_TRACK,
        "audio_next" => VK_MEDIA_NEXT_TRACK,
        _ => return plain_key_code(name),
    };
    Some(virtual_key.0.into())
}

/// Letters, digits, F1..F24 and digits of the numpad.
fn plain_key_code(name: &str) -> Option<u32> {
    if let [letter] = name.as_bytes() {
        return letter.is_ascii_alphanumeric().then(|| letter.to_ascii_uppercase().into());
    }
    if let Some(digit) = name.strip_prefix("numpad_") {
        return digit.parse::<u32>().ok().filter(|d| *d <= 9).map(|d| u32::from(VK_NUMPAD0.0) + d);
    }
    let number = name.strip_prefix('f')?.parse::<u32>().ok()?;
    (1..=24).contains(&number).then(|| u32::from(VK_F1.0) + number - 1)
}
