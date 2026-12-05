//! Every job a button can have, in groups: General, In-app Gyro, Switch Input, Media
//! Keys, PS Input, Windows, Mouse Click, plus any keyboard key caught with PRESS A KEY.
//! A remap value is "default", "none", a button key ("a", "gl"...), or one of the keys below.

use crate::model::MouseBtn;
use crate::win;

/// (value, label shown, group). The PS Input group only shows in PS4 mode.
pub fn targets_all() -> Vec<(String, String, &'static str)> {
    let mut v: Vec<(String, String, &'static str)> = Vec::new();
    let mut add = |k: &str, l: &str, g: &'static str| v.push((k.to_string(), l.to_string(), g));
    add("default", "DEFAULT", "GENERAL");
    add("none", "NONE", "GENERAL");
    add("profile:next", "CHANGE PROFILE", "GENERAL");
    add("gyro:hold", "IN-APP GYRO (HOLD)", "IN-APP GYRO");
    add("gyro:lock", "GYRO LOCK (TOGGLE)", "IN-APP GYRO");
    add("gyro:calibrate", "GYRO CALIBRATION", "IN-APP GYRO");
    for (k, l) in [
        ("zl", "ZL"), ("l", "L"), ("minus", "MINUS"), ("capt", "CAPTURE"), ("l_stk", "L STICK"), ("a", "A"), ("x", "X"),
        ("zr", "ZR"), ("r", "R"), ("plus", "PLUS"), ("home", "HOME"), ("r_stk", "R STICK"), ("b", "B"), ("y", "Y"),
        ("up", "UP"), ("down", "DOWN"), ("left", "LEFT"), ("right", "RIGHT"), ("c", "CHAT"), ("gl", "GL"), ("gr", "GR"),
    ] {
        add(k, l, "SWITCH INPUT");
    }
    for (k, l) in [
        ("media:playpause", "PLAY / PAUSE"), ("media:stop", "STOP"), ("media:next", "NEXT TRACK"), ("media:prev", "PREVIOUS TRACK"),
        ("media:volup", "VOLUME UP"), ("media:voldown", "VOLUME DOWN"), ("media:mute", "MEDIA MUTE"),
    ] {
        add(k, l, "MEDIA KEYS");
    }
    for (k, l) in [
        // "PS TRACKPAD" in full, so nobody reads them as the stick clicks (Mel, 05/12/2026).
        ("ps:ltouch", "PS TRACKPAD LEFT TOUCH"), ("ps:rtouch", "PS TRACKPAD RIGHT TOUCH"), ("ps:click", "PS TRACKPAD CLICK"),
        ("ps:lclick", "PS TRACKPAD LEFT CLICK"), ("ps:rclick", "PS TRACKPAD RIGHT CLICK"),
    ] {
        add(k, l, "PS INPUT");
    }
    for (k, l) in [("combo:gamebar", "GAME BAR"), ("combo:prtsc", "PRTSC"), ("combo:osk", "ON-SCREEN KEYBOARD"), ("combo:taskmgr", "TASK MANAGER"), ("combo:hdr", "HDR TOGGLE")] {
        add(k, l, "WINDOWS");
    }
    for (k, l) in [("mouse:left", "M1 LEFT CLICK"), ("mouse:middle", "M2 MIDDLE CLICK"), ("mouse:right", "M3 RIGHT CLICK"), ("mouse:back", "M4 BACKWARD"), ("mouse:forward", "M5 FORWARD")] {
        add(k, l, "MOUSE CLICK");
    }
    // No keyboard keys in the list (Mel, 05/12/2026): PRESS A KEY catches any key of the
    // keyboard or button of the mouse, and label_of names it.
    v
}

/// The name of a job as Mel reads it: the list's label, or the key's own name for a key caught
/// with PRESS A KEY (any key of the keyboard, not only the ones in the list).
pub fn label_of(value: &str) -> String {
    if let Some(t) = targets_all().into_iter().find(|t| t.0 == value) {
        return t.1;
    }
    match value.strip_prefix("key:").and_then(|n| n.parse::<u16>().ok()) {
        Some(vk) => format!("KEY {}", win::key_name(vk)),
        None => value.to_uppercase(),
    }
}

/// What PRESS A KEY caught, as a remap value: a mouse button or a keyboard key.
pub fn value_of_vk(vk: u16) -> String {
    match vk {
        0x01 => "mouse:left".into(),
        0x02 => "mouse:right".into(),
        0x04 => "mouse:middle".into(),
        0x05 => "mouse:back".into(),
        0x06 => "mouse:forward".into(),
        v => format!("key:{v}"),
    }
}

/// The choices for one emu mode (PS Input only in PS4 mode).
pub fn targets(ps: bool) -> Vec<(String, String)> {
    targets_all()
        .into_iter()
        .filter(|t| t.2 != "PS INPUT" || ps)
        .map(|t| (t.0, format!("{} · {}", t.2, t.1)))
        .collect()
}

/// What a button does when left at DEFAULT and the mode gives it a job of its own
/// CAPTURE takes a screenshot (PrtSc); in PS4 mode GL and GR touch the touchpad.
pub fn mode_default(key: &str, ps: bool) -> Option<&'static str> {
    match key {
        "capt" => Some("combo:prtsc"),
        "gl" if ps => Some("ps:ltouch"),
        "gr" if ps => Some("ps:rtouch"),
        _ => None,
    }
}

/// The keys an action holds down while its button is held.
fn keys_of(action: &str) -> Vec<u16> {
    match action {
        "media:playpause" => vec![0xB3],
        "media:next" => vec![0xB0],
        "media:prev" => vec![0xB1],
        "media:stop" => vec![0xB2],
        "media:volup" => vec![0xAF],
        "media:voldown" => vec![0xAE],
        "media:mute" => vec![0xAD],
        "combo:taskmgr" => vec![0x11, 0x10, 0x1B],
        "combo:gamebar" => vec![0x5B, 0x47],
        "combo:prtsc" => vec![0x2C],
        "combo:osk" => vec![0x5B, 0x11, 0x4F],
        "combo:hdr" => vec![0x5B, 0x12, 0x42],
        a => a.strip_prefix("key:").and_then(|n| n.parse().ok()).map(|v| vec![v]).unwrap_or_default(),
    }
}

fn mouse_of(action: &str) -> Option<MouseBtn> {
    match action {
        "mouse:left" => Some(MouseBtn::Left),
        "mouse:right" => Some(MouseBtn::Right),
        "mouse:middle" => Some(MouseBtn::Middle),
        "mouse:back" => Some(MouseBtn::X1),
        "mouse:forward" => Some(MouseBtn::X2),
        _ => None,
    }
}

/// Presses what newly started and lets go of what stopped (keys, media, mouse buttons).
pub fn apply(before: &[String], now: &[String]) {
    for a in now.iter().filter(|a| !before.contains(a)) {
        if let Some(m) = mouse_of(a) {
            win::mouse_button(m, true);
        }
        for k in keys_of(a) {
            win::key(k, true);
        }
    }
    for a in before.iter().filter(|a| !now.contains(a)) {
        if let Some(m) = mouse_of(a) {
            win::mouse_button(m, false);
        }
        for k in keys_of(a).into_iter().rev() {
            win::key(k, false);
        }
    }
}
