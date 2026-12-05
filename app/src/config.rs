//! Settings and profiles, kept as JSON in %APPDATA%\Pixel Neon Switch Pro 2\config.json.

use crate::proto::GcTrigger;
use crate::vpad::Emu;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::PathBuf;

/// Where a physical stick goes (gui JOYSTICK_OPTIONS: Default, R Joystick, L Joystick... ).
#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub enum StickMode {
    Default,
    ToLeft,
    ToRight,
    Off,
}

impl StickMode {
    pub const ALL: [StickMode; 4] = [StickMode::Default, StickMode::ToLeft, StickMode::ToRight, StickMode::Off];
    pub fn label(self) -> &'static str {
        match self {
            StickMode::Default => "DEFAULT",
            StickMode::ToLeft => "L JOYSTICK",
            StickMode::ToRight => "R JOYSTICK",
            StickMode::Off => "NONE",
        }
    }
}

/// Auto disconnect: OFF, after a time without input, or after a time connected.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub enum AutoOff {
    Off,
    Inactive,
    Absolute,
}

/// When the gyroscope moves the mouse (HOLD a button, or ALWAYS).
#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub enum GyroMode {
    Off,
    Hold,
    Always,
}

#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Profile {
    pub name: String,
    pub emu: Emu,
    /// Layout Xbox: by position (Switch B is Xbox A). Layout Switch: by the printed letter.
    pub layout_xbox: bool,
    /// Rumble mode Xbox (the game's two motors) or Switch.
    pub rumble_xbox: bool,
    /// 0..10.
    pub rumble_strength: i32,
    /// A remappable button's key → "default", "none" or another button's key.
    pub remap: BTreeMap<String, String>,
    pub left_stick: StickMode,
    pub right_stick: StickMode,
    /// Deadzone percent per family (Pro, Joy-Con, GameCube) and side (left, right).
    pub deadzone: [[i32; 2]; 3],
    pub gc_trigger: GcTrigger,
    pub gyro_mode: GyroMode,
    /// The button held for HOLD (a REMAPPABLE key).
    pub gyro_button: String,
    /// Sensitivity × 10 (4.0 → 40).
    pub gyro_sens: i32,
    pub gyro_invert_x: bool,
    pub gyro_invert_y: bool,
}

impl Default for Profile {
    fn default() -> Profile {
        Profile {
            name: "Default".into(),
            emu: Emu::Xbox360,
            layout_xbox: true,
            rumble_xbox: true,
            rumble_strength: 5,
            remap: BTreeMap::new(),
            left_stick: StickMode::Default,
            right_stick: StickMode::Default,
            deadzone: [[10, 10]; 3],
            gc_trigger: GcTrigger::AtMax,
            gyro_mode: GyroMode::Off,
            gyro_button: "zl".into(),
            gyro_sens: 40,
            gyro_invert_x: false,
            gyro_invert_y: false,
        }
    }
}

impl Profile {
    pub fn named(name: &str) -> Profile {
        Profile { name: name.to_string(), ..Profile::default() }
    }
}

#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    pub profiles: Vec<Profile>,
    pub active: usize,
    pub theme: String,
    pub combine_joycons: bool,
    /// A single Joy-Con on its own is held sideways.
    pub single_sideways: bool,
    pub start_minimized: bool,
    /// ALWAYS ON TOP: the window stays above the others.
    pub always_on_top: bool,
    pub auto_disconnect: AutoOff,
    pub auto_days: i32,
    pub auto_hours: i32,
    pub auto_minutes: i32,
    /// Hide the real controller from games with HidHide (only Nintendo devices are hidden).
    pub hide_real: bool,
    /// The window goes to the notification area when it's minimized. Off by default: Mel wants
    /// minimize to go to the taskbar (05/12/2026). New key, so the old "tray": true is forgotten.
    #[serde(rename = "tray_on_minimize")]
    pub tray: bool,
    pub ui_scale: i32,
    /// Controllers paired to this PC (address → name), to show them in the list.
    pub known: BTreeMap<String, String>,
    /// The Cemuhook (DSU) motion server for emulators, on 127.0.0.1:26760.
    pub cemuhook: bool,
    /// Read the Pro Controller 2 through its USB cable too.
    pub wired_usb: bool,
    /// The gyroscope's resting offset per axis, in raw units (CALIBRATE GYRO).
    pub gyro_bias: [f32; 3],
    /// Stick calibrations read from each controller, so a reconnect is faster.
    pub calib: BTreeMap<String, [crate::proto::StickCal; 2]>,
}

impl Default for Config {
    fn default() -> Config {
        Config {
            profiles: vec![Profile::default()],
            active: 0,
            theme: "NEON".into(),
            combine_joycons: true,
            single_sideways: true,
            start_minimized: false,
            always_on_top: false,
            auto_disconnect: AutoOff::Off,
            auto_days: 0,
            auto_hours: 0,
            auto_minutes: 10,
            hide_real: false,
            tray: false,
            ui_scale: 100,
            known: BTreeMap::new(),
            cemuhook: true,
            wired_usb: true,
            gyro_bias: [0.0; 3],
            calib: BTreeMap::new(),
        }
    }
}

impl Config {
    /// The auto disconnect time in seconds (days, hours and minutes added).
    pub fn auto_seconds(&self) -> u64 {
        (self.auto_days.max(0) as u64) * 86400 + (self.auto_hours.max(0) as u64) * 3600 + (self.auto_minutes.max(0) as u64) * 60
    }
    pub fn profile(&self) -> &Profile {
        &self.profiles[self.active.min(self.profiles.len() - 1)]
    }
    pub fn profile_mut(&mut self) -> &mut Profile {
        let i = self.active.min(self.profiles.len() - 1);
        &mut self.profiles[i]
    }
    pub fn fix(&mut self) {
        if self.profiles.is_empty() {
            self.profiles.push(Profile::default());
        }
        self.active = self.active.min(self.profiles.len() - 1);
        self.ui_scale = self.ui_scale.clamp(75, 150);
        self.auto_days = self.auto_days.clamp(0, 99);
        self.auto_hours = self.auto_hours.clamp(0, 23);
        self.auto_minutes = self.auto_minutes.clamp(0, 59);
        for p in &mut self.profiles {
            p.rumble_strength = p.rumble_strength.clamp(0, 10);
            p.gyro_sens = p.gyro_sens.clamp(1, 200);
            for f in &mut p.deadzone {
                for d in f.iter_mut() {
                    *d = (*d).clamp(0, 50);
                }
            }
        }
    }
}

pub fn dir() -> PathBuf {
    let base = std::env::var_os("APPDATA").map(PathBuf::from).unwrap_or_else(|| PathBuf::from("."));
    base.join("Pixel Neon Switch Pro 2")
}

pub fn load() -> Config {
    let mut c: Config = std::fs::read_to_string(dir().join("config.json")).ok().and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default();
    c.fix();
    c
}

pub fn save(c: &Config) {
    let d = dir();
    let _ = std::fs::create_dir_all(&d);
    if let Ok(s) = serde_json::to_string_pretty(c) {
        let tmp = d.join("config.json.tmp");
        if std::fs::write(&tmp, s).is_ok() {
            let _ = std::fs::rename(&tmp, d.join("config.json"));
        }
    }
}

/// Export: every profile in one file. Import adds those whose name isn't there yet.
pub fn export_profiles(c: &Config, path: &std::path::Path) -> bool {
    serde_json::to_string_pretty(&c.profiles).ok().map(|s| std::fs::write(path, s).is_ok()).unwrap_or(false)
}

pub fn import_profiles(c: &mut Config, path: &std::path::Path) -> usize {
    let Ok(s) = std::fs::read_to_string(path) else { return 0 };
    let Ok(list) = serde_json::from_str::<Vec<Profile>>(&s) else { return 0 };
    let mut n = 0;
    for mut p in list {
        let mut name = p.name.clone();
        let mut k = 2;
        while c.profiles.iter().any(|q| q.name == name) {
            name = format!("{} {k}", p.name);
            k += 1;
        }
        p.name = name;
        c.profiles.push(p);
        n += 1;
    }
    c.fix();
    n
}
