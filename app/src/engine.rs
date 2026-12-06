//! The heart: connected Pro Controllers 2 (Bluetooth or cable), one player each, and the loop
//! that turns their buttons into a virtual Xbox 360 / DualShock 4, keys and mouse, moves the
//! mouse with the gyroscope, feeds Cemuhook and brings the game's rumble back.

use crate::cemu::{self, PadData};
use crate::config::{self, Config, GyroMode, StickMode};
use crate::proto::{self, Input, Kind, StickCal};
use crate::vpad::{self, Emu, VState, VirtualPad};
use crate::win;
use std::collections::{BTreeMap, VecDeque};
use std::sync::atomic::{AtomicBool, AtomicIsize, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, Instant};

/// Gyro LSB per degree per second on the Pro Controller 2.
pub const GYRO_LSB_PER_DPS: f32 = 14.285714;
/// Accelerometer LSB per g.
pub const ACCEL_LSB_PER_G: f32 = 4096.0;
/// The gyro mouse: velocity = gyro (LSB) × sensitivity × 0.002 per input report.
pub const GYRO_ACCEL_FACTOR: f32 = 0.002;
/// Input reports per second the velocity above is counted in: estimated.
pub const REPORTS_PER_S: f32 = 125.0;

/// What the radio side needs from a connected controller: writing to it.
pub trait Writer: Send + Sync {
    fn leds(&self, player: usize);
    fn vibrate(&self, kind: Kind, counter: u8, frames: [proto::Vib; 3]);
    fn gamecube_rumble(&self, on: bool);
    fn close(&self);
}

pub struct Ctrl {
    pub addr: u64,
    pub kind: Kind,
    pub serial: String,
    pub wired: bool,
    pub input: Input,
    pub battery: Option<f32>,
    pub cal: [StickCal; 2],
    pub connected_at: Instant,
    pub last_input: Instant,
    /// Where the sticks were the last time they counted as touched (auto disconnect).
    pub act_ref: [(f32, f32); 2],
    /// The first neutral frame has come (or 1 s went by): inputs count from now on.
    pub settled: bool,
    pub writer: Option<Arc<dyn Writer>>,
    pub rumble_counter: u8,
    pub last_rumble: (u8, u8),
    pub last_rumble_at: Instant,
    pub demo: bool,
}

impl Ctrl {
    pub fn new(addr: u64, kind: Kind) -> Ctrl {
        let now = Instant::now();
        Ctrl {
            addr,
            kind,
            serial: String::new(),
            wired: false,
            input: Input::default(),
            battery: None,
            cal: [StickCal::default(); 2],
            connected_at: now,
            last_input: now,
            act_ref: [(0.0, 0.0); 2],
            settled: false,
            writer: None,
            rumble_counter: 0,
            last_rumble: (0, 0),
            last_rumble_at: now,
            demo: false,
        }
    }
}

/// A player: one Pro Controller 2.
#[derive(Clone, Debug, PartialEq)]
pub struct Player {
    pub ctrls: Vec<u64>,
}

pub struct State {
    pub cfg: Config,
    pub ctrls: BTreeMap<u64, Ctrl>,
    pub players: Vec<Player>,
    pub log: VecDeque<String>,
    pub radio: String,
    pub radio_ok: bool,
    pub connecting: Vec<u64>,
    /// Latency measured live (LATENCY line of the window).
    pub lat: Latency,
    /// A controller let go a moment ago: its adverts are left alone until then, so it can fall
    /// asleep instead of being caught again at once.
    pub resting: std::collections::HashMap<u64, Instant>,
    pub vpad_status: Vec<String>,
    /// What each player sends to the game right now.
    pub out: Vec<VState>,
    pub dirty_cfg: bool,
    /// CALIBRATE GYRO asked: samples gathered until this time.
    pub gyro_cal_until: Option<Instant>,
    pub gyro_cal_sum: ([f64; 3], u32),
    pub cemuhook_on: bool,
}

pub struct Shared {
    pub st: Mutex<State>,
    pub headless: bool,
    pub quit: AtomicBool,
    pub hwnd: AtomicIsize,
    pub ui_ctx: Mutex<Option<eframe::egui::Context>>,
    /// A new report wakes the engine at once instead of waiting for its 4 ms tick.
    pub wake: (Mutex<bool>, Condvar),
}

impl Shared {
    pub fn new(cfg: Config, headless: bool) -> Arc<Shared> {
        Arc::new(Shared {
            st: Mutex::new(State {
                cfg,
                ctrls: BTreeMap::new(),
                players: Vec::new(),
                log: VecDeque::new(),
                radio: "Starting…".into(),
                radio_ok: false,
                connecting: Vec::new(),
                lat: Latency::default(),
                resting: std::collections::HashMap::new(),
                vpad_status: Vec::new(),
                out: Vec::new(),
                dirty_cfg: false,
                gyro_cal_until: None,
                gyro_cal_sum: ([0.0; 3], 0),
                cemuhook_on: false,
            }),
            headless,
            quit: AtomicBool::new(false),
            hwnd: AtomicIsize::new(0),
            ui_ctx: Mutex::new(None),
            wake: (Mutex::new(false), Condvar::new()),
        })
    }

    /// A report came in: the engine sends it to the game now.
    pub fn kick(&self) {
        *self.wake.0.lock().unwrap() = true;
        self.wake.1.notify_one();
    }

    /// Every controller report asked for a frame (65 a second by Bluetooth, 250 by cable): now
    /// 30 frames a second at most (egui keeps the earliest deadline), none while minimized.
    pub fn repaint(&self) {
        if win::is_minimized(self.hwnd.load(Ordering::SeqCst)) {
            return;
        }
        if let Some(c) = self.ui_ctx.lock().unwrap().as_ref() {
            c.request_repaint_after(Duration::from_millis(33));
        }
    }

    pub fn log(&self, s: impl Into<String>) {
        self.st.lock().unwrap().log_line(s);
    }
}

impl State {
    pub fn log_line(&mut self, s: impl Into<String>) {
        let s = s.into();
        let t = local_time();
        // Also on disk, so a failed connection can be read after the fact: %APPDATA%\...\log.txt
        if let Some(d) = std::env::var_os("APPDATA") {
            use std::io::Write;
            let p = std::path::PathBuf::from(d).join("Pixel Neon Switch Pro 2").join("log.txt");
            if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(p) {
                let _ = writeln!(f, "{t}  {s}");
            }
        }
        self.log.push_back(format!("{t}  {s}"));
        while self.log.len() > 200 {
            self.log.pop_front();
        }
    }

    pub fn player_of(&self, addr: u64) -> Option<usize> {
        self.players.iter().position(|p| p.ctrls.contains(&addr))
    }

    pub fn update_leds(&self) {
        for (i, p) in self.players.iter().enumerate() {
            for a in &p.ctrls {
                if let Some(w) = self.ctrls.get(a).and_then(|c| c.writer.clone()) {
                    w.leds(i + 1);
                }
            }
        }
    }

    /// A new controller takes the next player.
    pub fn add_ctrl(&mut self, c: Ctrl) {
        // A fresh measure for each new connection (Bluetooth and cable don't mix).
        self.lat = Latency::default();
        let addr = c.addr;
        self.ctrls.insert(addr, c);
        if self.player_of(addr).is_none() && self.players.len() < proto::MAX_PLAYERS {
            self.players.push(Player { ctrls: vec![addr] });
        }
        self.update_leds();
    }

    pub fn remove_ctrl(&mut self, addr: u64) {
        self.resting.insert(addr, Instant::now() + Duration::from_secs(10));
        if let Some(c) = self.ctrls.remove(&addr) {
            if let Some(w) = c.writer {
                w.close();
            }
        }
        // Lets the Bluetooth link go too, so the controller can fall asleep.
        #[cfg(windows)]
        crate::ble::forget(addr);
        for p in &mut self.players {
            p.ctrls.retain(|a| *a != addr);
        }
        self.players.retain(|p| !p.ctrls.is_empty());
        self.update_leds();
    }

    /// The parse settings for one controller, from the active profile.
    pub fn parse_cfg(&self, addr: u64) -> proto::ParseCfg {
        let p = self.cfg.profile();
        let (kind, cal) = self.ctrls.get(&addr).map(|c| (c.kind, c.cal)).unwrap_or((Kind::Pro2, [StickCal::default(); 2]));
        let dz = p.deadzone[kind.family()];
        proto::ParseCfg {
            cal_left: cal[0],
            cal_right: cal[1],
            deadzone: (dz[0] as f32 / 100.0, dz[1] as f32 / 100.0),
            gc_mode: p.gc_trigger,
            gc_cal: [36, 190, 240, 36, 190, 240],
        }
    }

    /// One input report from a controller (called by the radio or the cable).
    pub fn on_report(&mut self, addr: u64, data: &[u8]) -> bool {
        let pc = self.parse_cfg(addr);
        let now = Instant::now();
        if let Some(prev) = self.lat.last_report {
            push_ms(&mut self.lat.radio, now.duration_since(prev));
        }
        self.lat.last_report = Some(now);
        self.lat.pending.get_or_insert(now);
        let n = DIAG_REPORTS.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        if n == 0 || n == 200 {
            self.log_line(format!("input: report #{n}, {} bytes, first {:02X?}", data.len(), &data[..data.len().min(16)]));
        }
        let Some(c) = self.ctrls.get_mut(&addr) else { return false };
        let Some(inp) = proto::parse_input(c.kind, data, &pc) else { return false };
        if !c.settled {
            if inp.buttons & proto::PHYSICAL == 0 || c.connected_at.elapsed() >= Duration::from_secs(1) {
                c.settled = true;
            } else {
                return false;
            }
        }
        // Activity for INACTIVE auto disconnect: a button, or a stick really moved. A stick resting
        // with a 0 % deadzone shivers a little all the time; that never counts (Mel, 05/12/2026).
        let moved = |a: (f32, f32), b: (f32, f32)| ((a.0 - b.0).powi(2) + (a.1 - b.1).powi(2)).sqrt() > 0.12;
        if inp.buttons != c.input.buttons || moved(inp.left, c.act_ref[0]) || moved(inp.right, c.act_ref[1]) {
            c.last_input = Instant::now();
            c.act_ref = [inp.left, inp.right];
        }
        // Diagnostic (05/12/2026): the first button changes go to the log, to see whether presses
        // reach the app when the drawing stays dark.
        let diag = (inp.buttons != c.input.buttons && DIAG_LINES.fetch_add(1, std::sync::atomic::Ordering::Relaxed) < 30)
            .then(|| format!("input: buttons 0x{:08X}", inp.buttons));
        if let Some(v) = inp.battery_v {
            c.battery = Some(v);
        }
        c.input = inp;
        // CALIBRATE GYRO: average the resting gyro while the time runs.
        if let Some(until) = self.gyro_cal_until {
            if Instant::now() < until {
                let (s, n) = &mut self.gyro_cal_sum;
                s[0] += inp.gyro.0 as f64;
                s[1] += inp.gyro.1 as f64;
                s[2] += inp.gyro.2 as f64;
                *n += 1;
            }
        }
        if let Some(d) = diag {
            self.log_line(d);
        }
        true
    }
}

static DIAG_REPORTS: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
static DIAG_LINES: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);

/// The profile's remaps: a button set to NONE disappears, one set to another button presses
/// that one, anything else (a key, a media action, a mouse button, a PS input, a gyro or profile
/// action) is held while the button is held. A button left at DEFAULT gets its mode's own job
/// when it has one (actions::mode_default: CAPTURE takes a screenshot, CHAT is PS Mute...).
pub fn remap_mode(buttons: u32, remap: &BTreeMap<String, String>, ps: bool) -> (u32, Vec<String>) {
    let mut actions: Vec<String> = Vec::new();
    let mut out = 0u32;
    for (key, _, bit) in proto::REMAPPABLE {
        if buttons & bit == 0 {
            continue;
        }
        let set = remap.get(key).map(|s| s.as_str()).unwrap_or("default");
        let set = if set == "default" { crate::actions::mode_default(key, ps).unwrap_or("default") } else { set };
        match set {
            "default" => out |= bit,
            "none" => {}
            other => {
                if let Some(t) = proto::REMAPPABLE.iter().find(|r| r.0 == other) {
                    out |= t.2;
                } else if !actions.iter().any(|a| a == other) {
                    actions.push(other.to_string());
                }
            }
        }
    }
    let all: u32 = proto::REMAPPABLE.iter().fold(0, |a, r| a | r.2);
    (out | (buttons & !all), actions)
}

/// The Xbox-mode remap (no PS inputs), kept for the tests.
pub fn remap(buttons: u32, map: &BTreeMap<String, String>) -> (u32, Vec<String>) {
    let (b, a) = remap_mode(buttons, map, false);
    (b, a.into_iter().filter(|x| x != "combo:prtsc").collect())
}

/// What one player sends to the game, and the other actions it holds (keys, media, mouse,
/// "gyro:..." and "profile:...").
pub fn player_output(st: &State, p: &Player) -> (VState, Vec<String>) {
    let prof = st.cfg.profile();
    let ps = matches!(prof.emu, Emu::Ps4);
    let mut buttons = 0u32;
    let (mut left, mut right) = ((0.0f32, 0.0f32), (0.0f32, 0.0f32));
    let mut motion = ([0.0f32; 3], [0.0f32, 0.0, 1.0]);
    for a in &p.ctrls {
        let Some(c) = st.ctrls.get(a) else { continue };
        if !c.settled {
            continue;
        }
        buttons |= c.input.buttons;
        left = c.input.left;
        right = c.input.right;
        let m = cemu_pad(c, st.cfg.gyro_bias);
        motion = (m.gyro, m.accel);
    }
    let (buttons, all_actions) = remap_mode(buttons, &prof.remap, ps);
    let route = |m: StickMode, v: (f32, f32), l: &mut (f32, f32), r: &mut (f32, f32), own_left: bool| match m {
        StickMode::Default => {
            if own_left {
                *l = (l.0 + v.0, l.1 + v.1)
            } else {
                *r = (r.0 + v.0, r.1 + v.1)
            }
        }
        StickMode::ToLeft => *l = (l.0 + v.0, l.1 + v.1),
        StickMode::ToRight => *r = (r.0 + v.0, r.1 + v.1),
        StickMode::Off => {}
    };
    let (mut lo, mut ro) = ((0.0, 0.0), (0.0, 0.0));
    route(prof.left_stick, left, &mut lo, &mut ro, true);
    route(prof.right_stick, right, &mut lo, &mut ro, false);
    let clamp = |v: (f32, f32)| (v.0.clamp(-1.0, 1.0), v.1.clamp(-1.0, 1.0));
    let (lo, ro) = (clamp(lo), clamp(ro));
    let lt = if buttons & proto::ZL != 0 { 255 } else { 0 };
    let rt = if buttons & proto::ZR != 0 { 255 } else { 0 };
    let on = |m: u32| buttons & m != 0;
    let mut xb = 0u16;
    // Face buttons by position (layout Xbox: Switch B is Xbox A / Cross) or by the printed letter.
    let face = if prof.layout_xbox {
        [(proto::B, vpad::XB_A), (proto::A, vpad::XB_B), (proto::Y, vpad::XB_X), (proto::X, vpad::XB_Y)]
    } else {
        [(proto::A, vpad::XB_A), (proto::B, vpad::XB_B), (proto::X, vpad::XB_X), (proto::Y, vpad::XB_Y)]
    };
    for (sw, x) in face {
        if on(sw) {
            xb |= x;
        }
    }
    for (sw, x) in [
        (proto::L, vpad::XB_LB),
        (proto::R, vpad::XB_RB),
        (proto::MINUS, vpad::XB_BACK),
        (proto::PLUS, vpad::XB_START),
        (proto::L_STK, vpad::XB_LS),
        (proto::R_STK, vpad::XB_RS),
        (proto::UP, vpad::XB_UP),
        (proto::DOWN, vpad::XB_DOWN),
        (proto::LEFT, vpad::XB_LEFT),
        (proto::RIGHT, vpad::XB_RIGHT),
        (proto::HOME, vpad::XB_GUIDE),
    ] {
        if on(sw) {
            xb |= x;
        }
    }
    let mut v = VState { buttons: xb, lx: lo.0, ly: lo.1, rx: ro.0, ry: ro.1, lt, rt, gyro: motion.0, accel: motion.1, ..Default::default() };
    let mut rest = Vec::new();
    for a in all_actions {
        match a.as_str() {
            "ps:ltouch" => v.touch_l = true,
            "ps:rtouch" => v.touch_r = true,
            "ps:click" => v.touch_click = true,
            "ps:lclick" => {
                v.touch_l = true;
                v.touch_click = true;
            }
            "ps:rclick" => {
                v.touch_r = true;
                v.touch_click = true;
            }
            _ => rest.push(a),
        }
    }
    if !ps {
        v.touch_l = false;
        v.touch_r = false;
        v.touch_click = false;
    }
    (v, rest)
}

/// Is the gyro mouse moving now: its mode, a button set to IN-APP GYRO held, or GYRO LOCK on.
pub fn gyro_active(cfg: &Config, raw_buttons: u32, actions: &[String], locked: bool) -> bool {
    let p = cfg.profile();
    if locked || actions.iter().any(|a| a == "gyro:hold") {
        return true;
    }
    match p.gyro_mode {
        GyroMode::Off => false,
        GyroMode::Always => true,
        GyroMode::Hold => proto::REMAPPABLE.iter().find(|r| r.0 == p.gyro_button).map(|r| raw_buttons & r.2 != 0).unwrap_or(false),
    }
}

/// Mouse pixels for one step of `dt` seconds: velocity per report = gyro × sensitivity × 0.002.
/// Horizontal from the yaw axis (gyro z) and vertical from the pitch axis (gyro x): the axes
/// are estimated, INVERT X / Y fix them.
pub fn gyro_mouse_step(cfg: &Config, gyro: (i16, i16, i16), dt: f32) -> (f32, f32) {
    let p = cfg.profile();
    let b = cfg.gyro_bias;
    let sens = p.gyro_sens as f32 / 10.0;
    let yaw = gyro.2 as f32 - b[2];
    let pitch = gyro.0 as f32 - b[0];
    let k = sens * GYRO_ACCEL_FACTOR * REPORTS_PER_S * dt;
    let mut dx = -yaw * k;
    let mut dy = -pitch * k;
    if p.gyro_invert_x {
        dx = -dx;
    }
    if p.gyro_invert_y {
        dy = -dy;
    }
    (dx, dy)
}

/// One player's Cemuhook pad: motion in DS4 axes (x, z, -y), in g and degrees per second.
pub fn cemu_pad(c: &Ctrl, bias: [f32; 3]) -> PadData {
    let i = &c.input;
    let g = |v: i16, k: usize| (v as f32 - bias[k]) / GYRO_LSB_PER_DPS;
    let a = |v: i16| v as f32 / ACCEL_LSB_PER_G;
    let mut mac = [0u8; 6];
    mac.copy_from_slice(&c.addr.to_be_bytes()[2..8]);
    let battery = match c.battery.map(proto::battery_state) {
        Some(proto::Battery::High) => 5,
        Some(proto::Battery::Medium) => 3,
        Some(proto::Battery::Low) => 1,
        None => 0,
    };
    PadData {
        buttons: i.buttons,
        raw_left: i.raw_left,
        raw_right: i.raw_right,
        accel: [a(i.accel.0), a(i.accel.2), -a(i.accel.1)],
        gyro: [g(i.gyro.0, 0), g(i.gyro.2, 2), -g(i.gyro.1, 1)],
        battery,
        mac,
    }
}

/// The output loop: every 4 ms.
pub fn start(sh: Arc<Shared>) {
    std::thread::spawn(move || {
        let mut pads: Vec<VirtualPad> = Vec::new();
        let mut last_save = Instant::now();
        let mut last_auto = Instant::now();
        let mut held: Vec<String> = Vec::new();
        let mut special_before: Vec<String> = Vec::new();
        let mut gyro_locked = false;
        let mut mouse_rest = (0.0f32, 0.0f32);
        let mut last_tick = Instant::now();
        let mut server: Option<Arc<cemu::Server>> = None;
        let mut hidden: Option<bool> = None;
        // No controller and nothing pending: the loop sleeps until a report or the window wakes it.
        let mut idle = false;
        loop {
            if sh.quit.load(Ordering::SeqCst) {
                break;
            }
            {
                // Wait for a report (or 4 ms at most, for rumble, gyro and the rest).
                let mut w = sh.wake.0.lock().unwrap();
                if !*w {
                    let wait = if idle { Duration::from_secs(2) } else { Duration::from_millis(4) };
                    w = sh.wake.1.wait_timeout(w, wait).unwrap().0;
                }
                *w = false;
            }
            let dt = last_tick.elapsed().as_secs_f32().min(0.05);
            last_tick = Instant::now();
            let mut st = sh.st.lock().unwrap();
            let emu = st.cfg.profile().emu;
            let strength = st.cfg.profile().rumble_strength as f32;
            let rumble_on = st.cfg.profile().rumble_xbox;
            let n = st.players.len();
            let results: Vec<(VState, Vec<String>)> = st.players.iter().map(|p| player_output(&st, p)).collect();
            st.out = results.iter().map(|r| r.0).collect();
            // The special actions, on the press: CHANGE PROFILE, GYRO LOCK, GYRO CALIBRATION.
            let special: Vec<String> = results.iter().flat_map(|r| r.1.iter().filter(|a| a.starts_with("profile:") || a.starts_with("gyro:")).cloned()).collect();
            for a in special.iter().filter(|a| !special_before.contains(a)) {
                match a.as_str() {
                    "profile:next" => {
                        let k = st.cfg.profiles.len();
                        st.cfg.active = (st.cfg.active + 1) % k.max(1);
                        st.dirty_cfg = true;
                        let name = st.cfg.profile().name.clone();
                        st.log_line(format!("Profile: {name}"));
                    }
                    "gyro:lock" => gyro_locked = !gyro_locked,
                    "gyro:calibrate" => {
                        st.gyro_cal_until = Some(Instant::now() + Duration::from_millis(1500));
                        st.gyro_cal_sum = ([0.0; 3], 0);
                        st.log_line("Calibrating the gyro: keep the controller still…");
                    }
                    _ => {}
                }
            }
            special_before = special;
            // CALIBRATE GYRO finished: keep the average as the resting offset.
            if let Some(until) = st.gyro_cal_until {
                if Instant::now() >= until {
                    st.gyro_cal_until = None;
                    let (s, k) = st.gyro_cal_sum;
                    if k > 10 {
                        st.cfg.gyro_bias = [(s[0] / k as f64) as f32, (s[1] / k as f64) as f32, (s[2] / k as f64) as f32];
                        st.dirty_cfg = true;
                        st.log_line(format!("Gyro calibrated on {k} reports"));
                    } else {
                        st.log_line("Gyro calibration: no controller data came in");
                    }
                }
            }
            // The first player's controller drives the gyro mouse.
            let first = st.players.first().and_then(|p| p.ctrls.first()).and_then(|a| st.ctrls.get(a));
            let mut mouse = (0.0, 0.0);
            if let (Some(c), Some(r)) = (first, results.first()) {
                if c.settled && !c.demo && gyro_active(&st.cfg, c.input.buttons, &r.1, gyro_locked) && st.gyro_cal_until.is_none() {
                    mouse = gyro_mouse_step(&st.cfg, c.input.gyro, dt);
                }
            }
            // Cemuhook: the first four players.
            let want_cemu = st.cfg.cemuhook && !sh.headless;
            let cemu_pads: Vec<Option<PadData>> = st.players.iter().take(4).map(|p| p.ctrls.first().and_then(|a| st.ctrls.get(a)).filter(|c| c.settled).map(|c| cemu_pad(c, st.cfg.gyro_bias))).collect();
            if want_cemu && server.is_none() {
                server = cemu::Server::start();
                let ok = server.is_some();
                st.cemuhook_on = ok;
                st.log_line(if ok { format!("Cemuhook ready on 127.0.0.1:{}", cemu::PORT) } else { format!("Cemuhook: port {} is taken by another program", cemu::PORT) });
                if !ok {
                    st.cfg.cemuhook = false;
                }
            }
            if !want_cemu {
                st.cemuhook_on = false;
            }
            // Auto disconnect, checked every second:
            // INACTIVE counts from the last input, ABSOLUTE from the connection.
            let timeout = st.cfg.auto_seconds();
            if st.cfg.auto_disconnect != config::AutoOff::Off && timeout > 0 && last_auto.elapsed() >= Duration::from_secs(1) {
                last_auto = Instant::now();
                let limit = Duration::from_secs(timeout);
                let inactive = st.cfg.auto_disconnect == config::AutoOff::Inactive;
                let due: Vec<u64> = st.ctrls.values().filter(|c| !c.demo && (if inactive { c.last_input.elapsed() } else { c.connected_at.elapsed() }) >= limit).map(|c| c.addr).collect();
                for a in due {
                    let p = st.player_of(a).map(|i| i + 1).unwrap_or(0);
                    st.log_line(format!("Auto disconnect: player {p} {}", if inactive { "went past the time without input" } else { "went past the connection time" }));
                    st.remove_ctrl(a);
                }
            }
            let want_hidden = st.cfg.hide_real;
            if st.dirty_cfg && last_save.elapsed() > Duration::from_millis(500) {
                st.dirty_cfg = false;
                last_save = Instant::now();
                if !sh.headless {
                    config::save(&st.cfg);
                }
            }
            let players = st.players.clone();
            let pend = st.lat.pending.take();
            idle = n == 0 && st.ctrls.is_empty() && !st.dirty_cfg && st.gyro_cal_until.is_none() && hidden == Some(want_hidden) && (!want_cemu || server.is_some());
            drop(st);
            if sh.headless {
                continue;
            }
            // HidHide: hide the real controller from games when asked.
            if hidden != Some(want_hidden) {
                let first_time = hidden.is_none();
                hidden = Some(want_hidden);
                if want_hidden || !first_time {
                    let sh2 = sh.clone();
                    std::thread::spawn(move || {
                        let msg = crate::hidhide::set(want_hidden);
                        sh2.log(msg);
                    });
                }
            }
            if let Some(s) = &server {
                if want_cemu {
                    s.publish(&cemu_pads);
                }
            }
            // Keys, media and mouse buttons from the remaps.
            let now_held: Vec<String> = results.iter().flat_map(|r| r.1.iter().filter(|a| !a.starts_with("profile:") && !a.starts_with("gyro:")).cloned()).collect();
            crate::actions::apply(&held, &now_held);
            held = now_held;
            // Gyro mouse, keeping the fractions.
            mouse_rest.0 += mouse.0;
            mouse_rest.1 += mouse.1;
            let (mx, my) = (mouse_rest.0.trunc(), mouse_rest.1.trunc());
            if mx != 0.0 || my != 0.0 {
                crate::win::mouse_move(mx as i32, my as i32);
                mouse_rest.0 -= mx;
                mouse_rest.1 -= my;
            }
            let mut status = Vec::with_capacity(n);
            let mut rumbles = Vec::with_capacity(n);
            while pads.len() < n {
                pads.push(VirtualPad::new());
            }
            while pads.len() > n {
                if let Some(mut p) = pads.pop() {
                    p.set_kind(None);
                }
            }
            for (i, pad) in pads.iter_mut().enumerate() {
                pad.set_kind(Some(emu));
                pad.update(&results[i].0);
                if i == 0 {
                    if let Some(t) = pend {
                        push_ms(&mut sh.st.lock().unwrap().lat.app, t.elapsed());
                    }
                }
                status.push(pad.error.clone().unwrap_or_else(|| match emu {
                    Emu::Xbox360 => "XBOX 360".into(),
                    _ => "DUALSHOCK 4".into(),
                }));
                let r = pad.rumble.load(Ordering::SeqCst);
                rumbles.push((((r >> 8) & 0xFF) as u8, (r & 0xFF) as u8));
            }
            let mut st = sh.st.lock().unwrap();
            st.vpad_status = status;
            if !rumble_on {
                continue;
            }
            for (i, p) in players.iter().enumerate() {
                let (large, small) = rumbles.get(i).copied().unwrap_or((0, 0));
                for a in &p.ctrls {
                    let Some(c) = st.ctrls.get_mut(a) else { continue };
                    let Some(w) = c.writer.clone() else { continue };
                    let changed = c.last_rumble != (large, small);
                    let again = (large > 0 || small > 0) && c.last_rumble_at.elapsed() > Duration::from_millis(50);
                    if !changed && !again {
                        continue;
                    }
                    c.last_rumble = (large, small);
                    c.last_rumble_at = Instant::now();
                    c.rumble_counter = c.rumble_counter.wrapping_add(1);
                    let f = proto::rumble_frame(c.kind, large, small, strength);
                    w.vibrate(c.kind, c.rumble_counter, [f; 3]);
                }
            }
        }
    });
}

pub fn short_addr(a: u64) -> String {
    let b = a.to_be_bytes();
    format!("{:02X}:{:02X}:{:02X}:{:02X}:{:02X}:{:02X}", b[2], b[3], b[4], b[5], b[6], b[7])
}

fn local_time() -> String {
    #[cfg(windows)]
    {
        #[repr(C)]
        struct SystemTime {
            y: u16,
            m: u16,
            dw: u16,
            d: u16,
            h: u16,
            mi: u16,
            s: u16,
            ms: u16,
        }
        extern "system" {
            fn GetLocalTime(t: *mut SystemTime);
        }
        let mut t = SystemTime { y: 0, m: 0, dw: 0, d: 0, h: 0, mi: 0, s: 0, ms: 0 };
        unsafe { GetLocalTime(&mut t) };
        let _ = (t.y, t.m, t.dw, t.d, t.ms);
        format!("{:02}:{:02}:{:02}", t.h, t.mi, t.s)
    }
    #[cfg(not(windows))]
    {
        String::new()
    }
}

/// A demo controller for the picture of the window (PNSP2_DEMO=1).
pub fn add_demo(st: &mut State) {
    let mut c = Ctrl::new(0x98B6E9000001, Kind::Pro2);
    c.demo = true;
    c.settled = true;
    c.battery = Some(3.9);
    c.serial = "DEMO".into();
    c.input.buttons = proto::A | proto::ZR | proto::GL;
    c.input.left = (0.35, 0.6);
    c.input.right = (-0.5, -0.2);
    st.add_ctrl(c);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn state() -> State {
        State {
            cfg: Config::default(),
            ctrls: BTreeMap::new(),
            players: vec![],
            log: VecDeque::new(),
            radio: String::new(),
            radio_ok: true,
            connecting: vec![],
            lat: Latency::default(),
            resting: std::collections::HashMap::new(),
            vpad_status: vec![],
            out: vec![],
            dirty_cfg: false,
            gyro_cal_until: None,
            gyro_cal_sum: ([0.0; 3], 0),
            cemuhook_on: false,
        }
    }

    #[test]
    fn xbox_layout_by_position() {
        let mut st = state();
        let mut c = Ctrl::new(1, Kind::Pro2);
        c.settled = true;
        c.input.buttons = proto::B | proto::ZL;
        st.add_ctrl(c);
        let (o, _) = player_output(&st, &st.players[0].clone());
        assert_eq!(o.buttons, vpad::XB_A);
        assert_eq!(o.lt, 255);
        st.cfg.profile_mut().layout_xbox = false;
        let (o, _) = player_output(&st, &st.players[0].clone());
        assert_eq!(o.buttons, vpad::XB_B);
    }

    #[test]
    fn remaps_to_buttons_and_actions() {
        let mut m = BTreeMap::new();
        m.insert("a".to_string(), "none".to_string());
        m.insert("gl".to_string(), "b".to_string());
        m.insert("gr".to_string(), "media:playpause".to_string());
        let (b, a) = remap(proto::A | proto::GL | proto::GR | proto::X, &m);
        assert_eq!(b, proto::B | proto::X);
        assert_eq!(a, vec!["media:playpause".to_string()]);
    }

    #[test]
    fn gyro_mouse_scale() {
        let mut cfg = Config::default();
        cfg.profile_mut().gyro_sens = 40;
        // 100 °/s of yaw for one second at sensitivity 4.
        let (dx, _) = gyro_mouse_step(&cfg, (0, 0, (100.0 * GYRO_LSB_PER_DPS) as i16), 1.0);
        assert!((dx.abs() - 1428.0 * 4.0 * 0.002 * 125.0).abs() < 5.0);
    }
}

/// Latency, measured live: the time between two reports of the controller (its radio), and the
/// time from a report's arrival to the virtual controller getting it (what this app adds).
#[derive(Default)]
pub struct Latency {
    pub last_report: Option<Instant>,
    pub pending: Option<Instant>,
    pub radio: VecDeque<f32>,
    pub app: VecDeque<f32>,
}

impl Latency {
    /// (average, spread) in ms of the last values, None before any.
    pub fn stats(v: &VecDeque<f32>) -> Option<(f32, f32)> {
        if v.is_empty() {
            return None;
        }
        let avg = v.iter().sum::<f32>() / v.len() as f32;
        let dev = (v.iter().map(|x| (x - avg).powi(2)).sum::<f32>() / v.len() as f32).sqrt();
        Some((avg, dev))
    }
}

fn push_ms(v: &mut VecDeque<f32>, d: Duration) {
    v.push_back(d.as_secs_f32() * 1000.0);
    while v.len() > 500 {
        v.pop_front();
    }
}
