//! The virtual controller a game sees, through the ViGEmBus driver: an Xbox 360 or a DualShock 4.
//! The game's rumble
//! comes back here so it can go on to the real controllers. Adapted from Steady Pad.

use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::Arc;

pub const XB_UP: u16 = 0x0001;
pub const XB_DOWN: u16 = 0x0002;
pub const XB_LEFT: u16 = 0x0004;
pub const XB_RIGHT: u16 = 0x0008;
pub const XB_START: u16 = 0x0010;
pub const XB_BACK: u16 = 0x0020;
pub const XB_LS: u16 = 0x0040;
pub const XB_RS: u16 = 0x0080;
pub const XB_LB: u16 = 0x0100;
pub const XB_RB: u16 = 0x0200;
pub const XB_GUIDE: u16 = 0x0400;
pub const XB_A: u16 = 0x1000;
pub const XB_B: u16 = 0x2000;
pub const XB_X: u16 = 0x4000;
pub const XB_Y: u16 = 0x8000;

#[derive(Clone, Copy, PartialEq, Eq, Debug, serde::Serialize, serde::Deserialize)]
pub enum Emu {
    Xbox360,
    Ps4,
}

/// What the virtual controller shows: Xbox buttons, sticks -1..1 (up positive), triggers 0..255.
#[derive(Clone, Copy, Default, PartialEq, Debug)]
pub struct VState {
    pub buttons: u16,
    /// The touchpad: a finger on its left half, on its right half, the pad pressed down
    /// (left touch, right touch, click).
    pub touch_l: bool,
    pub touch_r: bool,
    pub touch_click: bool,
    /// Motion: °/s (pitch, yaw, roll) and g (for the Cemuhook server).
    pub gyro: [f32; 3],
    pub accel: [f32; 3],
    pub lx: f32,
    pub ly: f32,
    pub rx: f32,
    pub ry: f32,
    pub lt: u8,
    pub rt: u8,
}

pub struct VirtualPad {
    kind: Option<Emu>,
    x360: Option<vigem_client::Xbox360Wired<vigem_client::Client>>,
    ds4: Option<vigem_client::DualShock4Wired<vigem_client::Client>>,
    last: Option<VState>,
    /// The game's rumble: large motor << 8 | small motor.
    pub rumble: Arc<AtomicU32>,
    pub error: Option<String>,
}

fn axis_i16(v: f32) -> i16 {
    (v.clamp(-1.0, 1.0) * 32767.0) as i16
}

fn axis_u8(v: f32) -> u8 {
    (128.0 + v.clamp(-1.0, 1.0) * 127.0).round() as u8
}

impl VirtualPad {
    pub fn new() -> VirtualPad {
        VirtualPad { kind: None, x360: None, ds4: None, last: None, rumble: Arc::new(AtomicU32::new(0)), error: None }
    }

    pub fn kind(&self) -> Option<Emu> {
        self.kind
    }

    /// Plugs in the asked controller (and unplugs the other one); None unplugs.
    pub fn set_kind(&mut self, k: Option<Emu>) {
        if k == self.kind && (k.is_none() || self.x360.is_some() || self.ds4.is_some()) {
            return;
        }
        self.x360 = None;
        self.ds4 = None;
        self.last = None;
        self.kind = None;
        self.rumble.store(0, Ordering::SeqCst);
        let Some(k) = k else { return };
        let client = match vigem_client::Client::connect() {
            Ok(c) => c,
            Err(e) => {
                self.error = Some(format!("ViGEmBus is not answering ({e:?}). Install ViGEmBus to play."));
                self.kind = Some(k);
                return;
            }
        };
        match k {
            Emu::Xbox360 => {
                let mut t = vigem_client::Xbox360Wired::new(client, vigem_client::TargetId::XBOX360_WIRED);
                if let Err(e) = t.plugin().and_then(|_| t.wait_ready()) {
                    self.error = Some(format!("The virtual Xbox 360 controller didn't start ({e:?})."));
                    self.kind = Some(k);
                    return;
                }
                if let Ok(n) = t.request_notification() {
                    let r = self.rumble.clone();
                    n.spawn_thread(move |_, data| {
                        r.store(((data.large_motor as u32) << 8) | data.small_motor as u32, Ordering::SeqCst);
                    });
                }
                self.x360 = Some(t);
            }
            Emu::Ps4 => {
                let mut t = vigem_client::DualShock4Wired::new(client, vigem_client::TargetId::DUALSHOCK4_WIRED);
                if let Err(e) = t.plugin().and_then(|_| t.wait_ready()) {
                    self.error = Some(format!("The virtual DualShock 4 didn't start ({e:?})."));
                    self.kind = Some(k);
                    return;
                }
                self.ds4 = Some(t);
            }
        }
        self.error = None;
        self.kind = Some(k);
    }

    pub fn update(&mut self, s: &VState) {
        if self.last.as_ref() == Some(s) {
            return;
        }
        self.last = Some(*s);
        if let Some(t) = &mut self.x360 {
            let g = vigem_client::XGamepad {
                buttons: vigem_client::XButtons { raw: s.buttons },
                left_trigger: s.lt,
                right_trigger: s.rt,
                thumb_lx: axis_i16(s.lx),
                thumb_ly: axis_i16(s.ly),
                thumb_rx: axis_i16(s.rx),
                thumb_ry: axis_i16(s.ry),
            };
            let _ = t.update(&g);
        }
        if let Some(t) = &mut self.ds4 {
            let on = |m: u16| s.buttons & m != 0;
            let (u, d, l, r) = (on(XB_UP), on(XB_DOWN), on(XB_LEFT), on(XB_RIGHT));
            let hat: u16 = match (u, r, d, l) {
                (true, true, _, _) => 1,
                (_, true, true, _) => 3,
                (_, _, true, true) => 5,
                (true, _, _, true) => 7,
                (true, _, _, _) => 0,
                (_, true, _, _) => 2,
                (_, _, true, _) => 4,
                (_, _, _, true) => 6,
                _ => 8,
            };
            let mut buttons = hat;
            for (m, ds) in [(XB_X, 0x10u16), (XB_A, 0x20), (XB_B, 0x40), (XB_Y, 0x80), (XB_LB, 0x100), (XB_RB, 0x200), (XB_BACK, 0x1000), (XB_START, 0x2000), (XB_LS, 0x4000), (XB_RS, 0x8000)] {
                if on(m) {
                    buttons |= ds;
                }
            }
            if s.lt > 30 {
                buttons |= 0x400;
            }
            if s.rt > 30 {
                buttons |= 0x800;
            }
            let mut special = 0u8;
            if on(XB_GUIDE) {
                special |= 1;
            }
            // A DualShock 4 through ViGEmBus only has the pad's click: a finger counts as one.
            if s.touch_click || s.touch_l || s.touch_r {
                special |= 2;
            }
            let rep = vigem_client::DS4Report {
                thumb_lx: axis_u8(s.lx),
                thumb_ly: axis_u8(-s.ly),
                thumb_rx: axis_u8(s.rx),
                thumb_ry: axis_u8(-s.ry),
                buttons,
                special,
                trigger_l: s.lt,
                trigger_r: s.rt,
            };
            let _ = t.update(&rep);
        }
    }
}
