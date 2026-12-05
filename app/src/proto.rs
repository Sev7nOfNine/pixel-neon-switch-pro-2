//! The Switch 2 controllers' Bluetooth LE protocol: service UUIDs, button bits, reports,
//! commands and rumble frames. Pure functions only: the radio is in `ble.rs`.

use crate::model::Btn;

pub const NINTENDO_COMPANY: u16 = 0x0553;
pub const NINTENDO_VID: u16 = 0x057E;
pub const JOYCON2_L: u16 = 0x2067;
pub const JOYCON2_R: u16 = 0x2066;
pub const PRO2: u16 = 0x2069;
pub const GAMECUBE: u16 = 0x2073;

pub const SERVICE: &str = "ab7de9be-89fe-49ad-828f-118f09df7fd0";
pub const INPUT_REPORT: &str = "ab7de9be-89fe-49ad-828f-118f09df7fd2";
pub const COMMAND_WRITE: &str = "649d4ac9-8eb7-4e6c-af44-1ea54fe5f005";
pub const COMMAND_RESPONSE: &str = "c765a961-d9d8-4d36-a20a-5315b111836a";
pub const VIB_PRO: &str = "cc483f51-9258-427d-a939-630c31f72b05";
pub const VIB_JOYCON_L: &str = "289326cb-a471-485d-a8f4-240c14f18241";
pub const VIB_JOYCON_R: &str = "fa19b0fb-cd1f-46a7-84a1-bbb09e00c149";

pub const MAX_PLAYERS: usize = 8;

// Switch button bits.
pub const Y: u32 = 0x0000_0001;
pub const X: u32 = 0x0000_0002;
pub const B: u32 = 0x0000_0004;
pub const A: u32 = 0x0000_0008;
pub const SR_R: u32 = 0x0000_0010;
pub const SL_R: u32 = 0x0000_0020;
pub const R: u32 = 0x0000_0040;
pub const ZR: u32 = 0x0000_0080;
pub const MINUS: u32 = 0x0000_0100;
pub const PLUS: u32 = 0x0000_0200;
pub const R_STK: u32 = 0x0000_0400;
pub const L_STK: u32 = 0x0000_0800;
pub const HOME: u32 = 0x0000_1000;
pub const CAPT: u32 = 0x0000_2000;
pub const C: u32 = 0x0000_4000;
pub const DOWN: u32 = 0x0001_0000;
pub const UP: u32 = 0x0002_0000;
pub const RIGHT: u32 = 0x0004_0000;
pub const LEFT: u32 = 0x0008_0000;
pub const SR_L: u32 = 0x0010_0000;
pub const SL_L: u32 = 0x0020_0000;
pub const L: u32 = 0x0040_0000;
pub const ZL: u32 = 0x0080_0000;
pub const GR: u32 = 0x0100_0000;
pub const GL: u32 = 0x0200_0000;
/// Every physical button (the settle gate looks at these).
pub const PHYSICAL: u32 = 0x03FF_FFFF;

/// The buttons a profile can remap, with their saved key and label.
pub const REMAPPABLE: [(&str, &str, u32); 25] = [
    ("zl", "ZL", ZL),
    ("l", "L", L),
    ("zr", "ZR", ZR),
    ("r", "R", R),
    ("minus", "MINUS", MINUS),
    ("plus", "PLUS", PLUS),
    ("capt", "CAPTURE", CAPT),
    ("home", "HOME", HOME),
    ("c", "CHAT", C),
    ("a", "A", A),
    ("b", "B", B),
    ("x", "X", X),
    ("y", "Y", Y),
    ("up", "UP", UP),
    ("down", "DOWN", DOWN),
    ("left", "LEFT", LEFT),
    ("right", "RIGHT", RIGHT),
    ("l_stk", "L STICK", L_STK),
    ("r_stk", "R STICK", R_STK),
    ("gl", "GL", GL),
    ("gr", "GR", GR),
    ("sll", "LEFT SL", SL_L),
    ("srl", "LEFT SR", SR_L),
    ("slr", "RIGHT SL", SL_R),
    ("srr", "RIGHT SR", SR_R),
];

pub fn bit_label(bit: u32) -> &'static str {
    REMAPPABLE.iter().find(|r| r.2 == bit).map(|r| r.1).unwrap_or("?")
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, serde::Serialize, serde::Deserialize)]
pub enum Kind {
    JoyConL,
    JoyConR,
    Pro2,
    GameCube,
}

impl Kind {
    pub fn from_pid(pid: u16) -> Option<Kind> {
        match pid {
            JOYCON2_L => Some(Kind::JoyConL),
            JOYCON2_R => Some(Kind::JoyConR),
            PRO2 => Some(Kind::Pro2),
            GAMECUBE => Some(Kind::GameCube),
            _ => None,
        }
    }
    pub fn name(self) -> &'static str {
        match self {
            Kind::JoyConL => "JOY-CON 2 (L)",
            Kind::JoyConR => "JOY-CON 2 (R)",
            Kind::Pro2 => "PRO CONTROLLER 2",
            Kind::GameCube => "NSO GAMECUBE",
        }
    }
    pub fn is_joycon(self) -> bool {
        matches!(self, Kind::JoyConL | Kind::JoyConR)
    }
    /// The deadzone family.
    pub fn family(self) -> usize {
        match self {
            Kind::Pro2 => 0,
            Kind::JoyConL | Kind::JoyConR => 1,
            Kind::GameCube => 2,
        }
    }
    pub fn vibration_uuid(self) -> Option<&'static str> {
        match self {
            Kind::Pro2 => Some(VIB_PRO),
            Kind::JoyConL => Some(VIB_JOYCON_L),
            Kind::JoyConR => Some(VIB_JOYCON_R),
            Kind::GameCube => None,
        }
    }
}

/// What an advertisement says.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Advert {
    pub pid: u16,
    /// The host this controller is paired to; 0 when it is in pairing mode.
    pub host: u64,
}

pub fn parse_advert(data: &[u8]) -> Option<Advert> {
    if data.len() < 16 {
        return None;
    }
    let vid = u16::from_le_bytes([data[3], data[4]]);
    let pid = u16::from_le_bytes([data[5], data[6]]);
    if vid != NINTENDO_VID || Kind::from_pid(pid).is_none() {
        return None;
    }
    let mut h = [0u8; 8];
    h[..6].copy_from_slice(&data[10..16]);
    Some(Advert { pid, host: u64::from_le_bytes(h) })
}

/// One command on the command channel: `id 91 01 sub 00 len 00 00 data`.
pub fn command(id: u8, sub: u8, data: &[u8]) -> Vec<u8> {
    let mut v = vec![id, 0x91, 0x01, sub, 0x00, data.len() as u8, 0x00, 0x00];
    v.extend_from_slice(data);
    v
}

/// The answer's data when it answers `id` with success.
pub fn answer(id: u8, buf: &[u8]) -> Option<&[u8]> {
    if buf.len() < 8 || buf[0] != id || buf[1] != 0x01 {
        return None;
    }
    Some(&buf[8..])
}

/// The start sequence; 01:01 is left out for the Pro Controller 2.
pub fn init_commands(kind: Kind) -> Vec<(u8, u8, Vec<u8>)> {
    let mut v: Vec<(u8, u8, Vec<u8>)> = vec![
        (0x03, 0x0d, vec![0x01, 0x00, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff]),
        (0x07, 0x01, vec![]),
        (0x16, 0x01, vec![]),
        (0x15, 0x03, vec![0x00]),
        (0x0c, 0x02, vec![0x94, 0x00, 0x00, 0x00]),
        (0x11, 0x03, vec![]),
        (0x0a, 0x08, vec![0x01, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0x35, 0x00, 0x46, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00]),
        (0x0c, 0x04, vec![0x94, 0x00, 0x00, 0x00]),
        (0x03, 0x0a, vec![0x09, 0x00, 0x00, 0x00]),
        (0x10, 0x01, vec![]),
        (0x01, 0x0c, vec![]),
        (0x01, 0x01, vec![0x00, 0x00, 0x00, 0x00]),
        (0x09, 0x07, vec![0x01, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00]),
    ];
    if kind == Kind::Pro2 {
        v.retain(|c| !(c.0 == 0x01 && c.1 == 0x01));
    }
    v
}

/// The input-mode write for Joy-Con 2 and GameCube.
pub const INPUT_MODE: [u8; 11] = [0x01, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x03, 0x30];

pub const ADDR_INFO: u32 = 0x0001_3000;
pub const CAL_FACTORY: [u32; 2] = [0x0130A8, 0x0130E8];
pub const CAL_USER: [u32; 2] = [0x1FC042, 0x1FC062];

/// Memory read (02:04): `len 7e 00 00 address`.
pub fn read_memory(len: u8, addr: u32) -> Vec<u8> {
    let mut d = vec![len, 0x7e, 0x00, 0x00];
    d.extend_from_slice(&addr.to_le_bytes());
    command(0x02, 0x04, &d)
}

/// The bytes read, once the answer is checked (length and address echoed back).
pub fn memory_bytes(len: u8, addr: u32, data: &[u8]) -> Option<Vec<u8>> {
    if data.len() < 8 || data[0] != len || u32::from_le_bytes([data[4], data[5], data[6], data[7]]) != addr {
        return None;
    }
    Some(data[8..].to_vec())
}

pub const LED_PATTERN: [u8; 9] = [0x00, 0x01, 0x03, 0x07, 0x0F, 0x09, 0x05, 0x0D, 0x06];

pub fn set_leds(player: usize) -> Vec<u8> {
    command(0x09, 0x07, &[LED_PATTERN[player.min(8)], 0, 0, 0])
}

/// Pairing a new controller to this PC.
pub fn pair_commands(host: u64) -> Vec<Vec<u8>> {
    let mac = &host.to_le_bytes()[..6];
    let mut d = vec![0x00, 0x02];
    d.extend_from_slice(mac);
    d.extend_from_slice(mac);
    vec![
        command(0x15, 0x01, &d),
        command(0x15, 0x04, &[0x00, 0xea, 0xbd, 0x47, 0x13, 0x89, 0x35, 0x42, 0xc6, 0x79, 0xee, 0x07, 0xf2, 0x53, 0x2c, 0x6c, 0x31]),
        command(0x15, 0x02, &[0x00, 0x40, 0xb0, 0x8a, 0x5f, 0xcd, 0x1f, 0x9b, 0x41, 0x12, 0x5c, 0xac, 0xc6, 0x3f, 0x38, 0xa0, 0x73]),
        command(0x15, 0x03, &[0x00]),
    ]
}

/// GameCube: features 0x27, init then enable.
pub fn features(flags: u8) -> [Vec<u8>; 2] {
    [command(0x0c, 0x02, &[flags, 0, 0, 0]), command(0x0c, 0x04, &[flags, 0, 0, 0])]
}

pub fn stick_xy(b: &[u8]) -> (u16, u16) {
    let v = b[0] as u32 | (b[1] as u32) << 8 | (b[2] as u32) << 16;
    ((v & 0xFFF) as u16, (v >> 12) as u16)
}

#[derive(Clone, Copy, PartialEq, Debug, serde::Serialize, serde::Deserialize)]
pub struct StickCal {
    pub center: (i32, i32),
    pub max: (i32, i32),
    pub min: (i32, i32),
}

impl Default for StickCal {
    fn default() -> StickCal {
        StickCal { center: (2048, 2048), max: (1500, 1500), min: (1500, 1500) }
    }
}

impl StickCal {
    pub fn gamecube() -> StickCal {
        StickCal { center: (2048, 2048), max: (2047, 2047), min: (2047, 2047) }
    }
    /// Decodes 9+ bytes; None when the values aren't plausible.
    pub fn parse(d: &[u8]) -> Option<StickCal> {
        if d.len() < 9 {
            return None;
        }
        let c = stick_xy(&d[0..3]);
        let mn = stick_xy(&d[3..6]);
        let mx = stick_xy(&d[6..9]);
        let (cx, cy) = (c.0 as i32, c.1 as i32);
        let (mx_x, mx_y, mn_x, mn_y) = (mx.0 as i32, mx.1 as i32, mn.0 as i32, mn.1 as i32);
        let bad_centre = !(1024..=3072).contains(&cx) || !(1024..=3072).contains(&cy);
        let bad_range = mx_x <= 0 || mx_y <= 0 || mn_x <= 0 || mn_y <= 0 || mx_x > 4095 - cx || mx_y > 4095 - cy || mn_x > cx || mn_y > cy;
        if bad_centre || bad_range {
            return None;
        }
        Some(StickCal { center: (cx, cy), max: (mx_x, mx_y), min: (mn_x, mn_y) })
    }
    fn axis(raw: i32, center: i32, max: i32, min: i32) -> f32 {
        let s = raw - center;
        if s >= 0 {
            (s as f32 / max.max(1) as f32).min(1.0)
        } else {
            -((-s) as f32 / min.max(1) as f32).min(1.0)
        }
    }
    /// -1..1 on both axes (up positive), with the gain and the radial deadzone.
    pub fn apply(&self, raw: (u16, u16), gain: f32, deadzone: f32) -> (f32, f32) {
        let x = (Self::axis(raw.0 as i32, self.center.0, self.max.0, self.min.0) * gain).clamp(-1.0, 1.0);
        let y = (Self::axis(raw.1 as i32, self.center.1, self.max.1, self.min.1) * gain).clamp(-1.0, 1.0);
        if (x * x + y * y).sqrt() < deadzone {
            (0.0, 0.0)
        } else {
            (x, y)
        }
    }
}

/// GameCube analog trigger mode (gui "Analog Trigger 100%").
#[derive(Clone, Copy, PartialEq, Eq, Debug, serde::Serialize, serde::Deserialize)]
pub enum GcTrigger {
    AtMax,
    AtBump,
    Hair,
}

/// One input report, decoded and calibrated.
#[derive(Clone, Copy, Default, PartialEq, Debug)]
pub struct Input {
    pub buttons: u32,
    pub raw_left: (u16, u16),
    pub raw_right: (u16, u16),
    pub left: (f32, f32),
    pub right: (f32, f32),
    /// 0..255.
    pub lt: u8,
    pub rt: u8,
    pub battery_v: Option<f32>,
    pub accel: (i16, i16, i16),
    pub gyro: (i16, i16, i16),
}

pub struct ParseCfg {
    pub cal_left: StickCal,
    pub cal_right: StickCal,
    pub deadzone: (f32, f32),
    pub gc_mode: GcTrigger,
    pub gc_cal: [u8; 6],
}

fn u16le(b: &[u8], i: usize) -> u16 {
    u16::from_le_bytes([b[i], b[i + 1]])
}
fn i16le(b: &[u8], i: usize) -> i16 {
    i16::from_le_bytes([b[i], b[i + 1]])
}

pub fn parse_input(kind: Kind, d: &[u8], cfg: &ParseCfg) -> Option<Input> {
    let mut p = Input::default();
    if kind == Kind::GameCube {
        if d.len() < 14 {
            return None;
        }
        let (b1, b2, b3) = (d[2], d[3], d[4]);
        let mut b = 0u32;
        let set = |b: &mut u32, on: bool, bit: u32| {
            if on {
                *b |= bit
            }
        };
        set(&mut b, b1 & 0x01 != 0, B);
        set(&mut b, b1 & 0x02 != 0, A);
        set(&mut b, b1 & 0x04 != 0, Y);
        set(&mut b, b1 & 0x08 != 0, X);
        set(&mut b, b1 & 0x20 != 0, R);
        set(&mut b, b1 & 0x40 != 0, PLUS);
        set(&mut b, b2 & 0x01 != 0, DOWN);
        set(&mut b, b2 & 0x02 != 0, RIGHT);
        set(&mut b, b2 & 0x04 != 0, LEFT);
        set(&mut b, b2 & 0x08 != 0, UP);
        set(&mut b, b2 & 0x20 != 0, L);
        set(&mut b, b3 & 0x01 != 0, HOME);
        set(&mut b, b3 & 0x02 != 0, CAPT);
        set(&mut b, b3 & 0x10 != 0, C);
        p.raw_left = stick_xy(&d[5..8]);
        p.raw_right = stick_xy(&d[8..11]);
        let cal = cfg.gc_cal;
        let (lraw, rraw) = (d[12], d[13]);
        let remap = |v: u8, lo: u8, hi: u8| -> u8 {
            let v = v.clamp(lo, hi.max(lo));
            if hi > lo {
                ((v - lo) as f32 / (hi - lo) as f32 * 255.0) as u8
            } else {
                0
            }
        };
        match cfg.gc_mode {
            GcTrigger::Hair => {
                let lt = cal[0] as f32 + (cal[2] as f32 - cal[0] as f32) * 0.05;
                let rt = cal[3] as f32 + (cal[5] as f32 - cal[3] as f32) * 0.05;
                p.lt = if lraw as f32 >= lt { 255 } else { 0 };
                p.rt = if rraw as f32 >= rt { 255 } else { 0 };
            }
            m => {
                let (lmax, rmax) = if m == GcTrigger::AtBump { (cal[1], cal[4]) } else { (cal[2], cal[5]) };
                p.lt = remap(lraw, cal[0], lmax);
                p.rt = remap(rraw, cal[3], rmax);
            }
        }
        if p.lt >= 128 {
            b |= ZL;
        }
        if p.rt >= 128 {
            b |= ZR;
        }
        if b1 & 0x10 != 0 {
            b |= ZR;
        }
        if b2 & 0x10 != 0 {
            b |= ZL;
        }
        b &= !(MINUS | R_STK | L_STK);
        p.buttons = b;
        if d.len() >= 46 {
            p.accel = (i16le(d, 34), i16le(d, 36), i16le(d, 38));
            p.gyro = (i16le(d, 40), i16le(d, 42), i16le(d, 44));
        }
    } else {
        if d.len() < 60 {
            return None;
        }
        p.buttons = u32::from_le_bytes([d[4], d[5], d[6], d[7]]);
        p.raw_left = stick_xy(&d[10..13]);
        p.raw_right = stick_xy(&d[13..16]);
        let v = u16le(d, 31) as f32 / 1000.0;
        if (2.5..=5.0).contains(&v) {
            p.battery_v = Some(v);
        }
        p.accel = (i16le(d, 48), i16le(d, 50), i16le(d, 52));
        p.gyro = (i16le(d, 54), i16le(d, 56), i16le(d, 58));
        p.lt = if p.buttons & ZL != 0 { 255 } else { 0 };
        p.rt = if p.buttons & ZR != 0 { 255 } else { 0 };
    }
    let gain = if kind.is_joycon() { 1.05 } else { 1.0 };
    p.left = cfg.cal_left.apply(p.raw_left, gain, cfg.deadzone.0);
    p.right = cfg.cal_right.apply(p.raw_right, gain, cfg.deadzone.1);
    Some(p)
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Battery {
    High,
    Medium,
    Low,
}

pub fn battery_state(v: f32) -> Battery {
    if v > 3.25 {
        Battery::High
    } else if v > 3.125 {
        Battery::Medium
    } else {
        Battery::Low
    }
}

/// One rumble frame.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Vib {
    pub lf_freq: u16,
    pub lf_amp: u16,
    pub hf_freq: u16,
    pub hf_amp: u16,
}

impl Default for Vib {
    fn default() -> Vib {
        Vib { lf_freq: 0x0E1, lf_amp: 0, hf_freq: 0x1E1, hf_amp: 0 }
    }
}

impl Vib {
    pub fn bytes(&self) -> [u8; 5] {
        let v: u64 = (self.lf_freq as u64 & 0x1FF) | ((self.lf_amp as u64 & 0x3FF) << 10) | ((self.hf_freq as u64 & 0x1FF) << 20) | ((self.hf_amp as u64 & 0x3FF) << 30);
        let b = v.to_le_bytes();
        [b[0], b[1], b[2], b[3], b[4]]
    }
}

/// The packet for the vibration characteristic: 00, then `50+counter` and three frames
/// (twice for the Pro Controller 2's two motors).
pub fn vibration_packet(kind: Kind, counter: u8, f: [Vib; 3]) -> Vec<u8> {
    let mut m = vec![0x50 + (counter & 0x0F)];
    for v in f {
        m.extend_from_slice(&v.bytes());
    }
    let mut out = vec![0x00];
    out.extend_from_slice(&m);
    if kind == Kind::Pro2 {
        out.extend_from_slice(&m);
    }
    out
}

/// GameCube rumble is on or off, on the command channel.
pub fn gamecube_rumble(on: bool) -> Vec<u8> {
    command(0x0a, 0x02, &[if on { 1 } else { 0 }, 0, 0, 0])
}

/// A game motor (0..255) as a raw amplitude: int(800 × motor / 256), softened above 560 into
/// 560 + 240·tanh((x − 560) / 240).
pub fn motor_amp(m: u8) -> f32 {
    let x = (800 * m as u32 / 256) as f32;
    if x <= 560.0 {
        x
    } else {
        (560.0 + 240.0 * ((x - 560.0) / 240.0).tanh()).floor()
    }
}

/// The game's two motors as a frame, in the Xbox rumble mode: large motor → LF, small → HF,
/// each × its multiplier, then capped at
/// 1023. The frequency mask is taken as 1 at the rest frequencies (estimated).
pub fn rumble_frame(kind: Kind, large: u8, small: u8, strength: f32) -> Vib {
    let pro = kind == Kind::Pro2;
    let (lf_cap, hf_cap) = if pro { (2.6, 2.0) } else { (0.84, 1.12) };
    let lf_mult = (strength / 5.0 * 2.0).min(lf_cap);
    let hf_mult = (strength / 5.0).min(hf_cap);
    let amp = |m: u8, mult: f32| ((motor_amp(m) * mult) as i64).clamp(0, 1023) as u16;
    Vib { lf_amp: amp(large, lf_mult), hf_amp: amp(small, hf_mult), ..Vib::default() }
}

/// The connection buzz: a bass thump, then a sharp click.
pub fn connect_buzz() -> [Vib; 2] {
    [
        Vib { lf_freq: 0x060, lf_amp: 0x350, hf_freq: 0x0C0, hf_amp: 0x250 },
        Vib { lf_freq: 0x0E1, lf_amp: 0x030, hf_freq: 0x1E2, hf_amp: 0x300 },
    ]
}

/// Which control of the neon drawing a Switch bit lights up.
pub fn art_btn_for(bit: u32) -> Option<Btn> {
    Some(match bit {
        X => Btn::Y,
        A => Btn::B,
        B => Btn::A,
        Y => Btn::X,
        L => Btn::LB,
        R => Btn::RB,
        ZL => Btn::LT,
        ZR => Btn::RT,
        MINUS => Btn::Back,
        PLUS => Btn::Start,
        L_STK => Btn::LS,
        R_STK => Btn::RS,
        UP => Btn::Up,
        DOWN => Btn::Down,
        LEFT => Btn::Left,
        RIGHT => Btn::Right,
        HOME => Btn::Guide,
        CAPT => Btn::Capture,
        C => Btn::Chat,
        GL => Btn::GL,
        GR => Btn::GR,
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn command_framing() {
        assert_eq!(command(0x09, 0x07, &[1, 0, 0, 0]), vec![0x09, 0x91, 0x01, 0x07, 0x00, 0x04, 0x00, 0x00, 1, 0, 0, 0]);
        assert_eq!(answer(0x09, &[0x09, 0x01, 0, 0, 0, 0, 0, 0, 7]), Some(&[7u8][..]));
        assert_eq!(answer(0x09, &[0x09, 0x02, 0, 0, 0, 0, 0, 0]), None);
    }

    #[test]
    fn advert() {
        let mut d = vec![0u8; 16];
        d[3] = 0x7E;
        d[4] = 0x05;
        d[5] = 0x69;
        d[6] = 0x20;
        let a = parse_advert(&d).unwrap();
        assert_eq!(a.pid, PRO2);
        assert_eq!(a.host, 0);
        assert!(parse_advert(&d[..15]).is_none());
    }

    #[test]
    fn init_sequence() {
        assert_eq!(init_commands(Kind::JoyConL).len(), 13);
        assert_eq!(init_commands(Kind::Pro2).len(), 12);
    }

    #[test]
    fn sticks() {
        assert_eq!(stick_xy(&[0x00, 0x08, 0x80]), (0x800, 0x800));
        let c = StickCal::default();
        assert_eq!(c.apply((2048, 2048), 1.0, 0.1), (0.0, 0.0));
        let (x, y) = c.apply((2048 + 1500, 2048), 1.0, 0.1);
        assert!((x - 1.0).abs() < 1e-6 && y == 0.0);
    }

    #[test]
    fn report() {
        let mut d = vec![0u8; 64];
        d[4] = 0x08; // A
        d[10..13].copy_from_slice(&[0x00, 0x08, 0x80]);
        d[13..16].copy_from_slice(&[0x00, 0x08, 0x80]);
        d[31..33].copy_from_slice(&3700u16.to_le_bytes());
        let cfg = ParseCfg { cal_left: StickCal::default(), cal_right: StickCal::default(), deadzone: (0.1, 0.1), gc_mode: GcTrigger::AtMax, gc_cal: [36, 190, 240, 36, 190, 240] };
        let p = parse_input(Kind::Pro2, &d, &cfg).unwrap();
        assert_eq!(p.buttons, A);
        assert_eq!(p.left, (0.0, 0.0));
        assert_eq!(battery_state(p.battery_v.unwrap()), Battery::High);
    }

    #[test]
    fn rumble_scale() {
        assert_eq!(motor_amp(0), 0.0);
        assert_eq!(motor_amp(128), 400.0);
        assert_eq!(motor_amp(255), 560.0 + (240.0f32 * ((796.0f32 - 560.0) / 240.0).tanh()).floor());
        let f = rumble_frame(Kind::Pro2, 128, 0, 5.0);
        assert_eq!((f.lf_amp, f.hf_amp), (800, 0));
    }

    #[test]
    fn rumble_bytes() {
        assert_eq!(Vib::default().bytes(), [0xE1, 0x00, 0x10, 0x1E, 0x00]);
        assert_eq!(vibration_packet(Kind::Pro2, 3, [Vib::default(); 3]).len(), 1 + 16 * 2);
        assert_eq!(vibration_packet(Kind::JoyConL, 3, [Vib::default(); 3])[1], 0x53);
    }
}
