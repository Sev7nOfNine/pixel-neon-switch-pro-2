//! The Cemuhook (DSU) motion server: emulators (Cemu,
//! Yuzu, Dolphin...) ask on UDP port 26760 and get each player's buttons, sticks and motion.
//! Listens on this computer only (127.0.0.1).

use std::collections::HashMap;
use std::net::{SocketAddr, UdpSocket};
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

pub const PORT: u16 = 26760;
const VERSION: u16 = 1001;
const MSG_VERSION: u32 = 0x100000;
const MSG_PORTS: u32 = 0x100001;
const MSG_DATA: u32 = 0x100002;

/// One pad, as the DSU protocol describes it.
#[derive(Clone, Copy, Default)]
pub struct PadData {
    pub buttons: u32,
    /// Raw 12-bit sticks (0..4095).
    pub raw_left: (u16, u16),
    pub raw_right: (u16, u16),
    /// g.
    pub accel: [f32; 3],
    /// Degrees per second: pitch, yaw, roll.
    pub gyro: [f32; 3],
    pub battery: u8,
    pub mac: [u8; 6],
}

pub struct Server {
    sock: UdpSocket,
    id: u32,
    counter: AtomicU32,
    clients: Mutex<HashMap<SocketAddr, Instant>>,
    pads: Mutex<[Option<PadData>; 4]>,
}

fn crc32(data: &[u8]) -> u32 {
    let mut crc = 0xFFFF_FFFFu32;
    for &b in data {
        crc ^= b as u32;
        for _ in 0..8 {
            crc = if crc & 1 != 0 { (crc >> 1) ^ 0xEDB8_8320 } else { crc >> 1 };
        }
    }
    !crc
}

/// Header "DSUS", version, length (after the 16-byte header), CRC32 over the whole packet
/// with its own field at zero, server id; then the message.
pub fn packet(id: u32, msg: &[u8]) -> Vec<u8> {
    let mut p = Vec::with_capacity(16 + msg.len());
    p.extend_from_slice(b"DSUS");
    p.extend_from_slice(&VERSION.to_le_bytes());
    p.extend_from_slice(&(msg.len() as u16).to_le_bytes());
    p.extend_from_slice(&0u32.to_le_bytes());
    p.extend_from_slice(&id.to_le_bytes());
    p.extend_from_slice(msg);
    let c = crc32(&p);
    p[8..12].copy_from_slice(&c.to_le_bytes());
    p
}

fn port_info(slot: u8, pad: Option<&PadData>) -> Vec<u8> {
    let mut m = MSG_PORTS.to_le_bytes().to_vec();
    match pad {
        Some(p) => {
            m.extend_from_slice(&[slot, 2, 2, 2]);
            m.extend_from_slice(&p.mac);
            m.push(p.battery);
        }
        None => {
            m.extend_from_slice(&[slot, 0, 0, 0]);
            m.extend_from_slice(&[0; 6]);
            m.push(0);
        }
    }
    m.push(0);
    m
}

/// The DSU pad data message: DS4 model, Bluetooth, buttons in two bytes,
/// Home, Capture as the touchpad, sticks 0..255 with Y up at 0, ZL/ZR analog, motion.
pub fn pad_message(slot: u8, counter: u32, p: &PadData, micros: u64) -> Vec<u8> {
    use crate::proto::*;
    let mut m = MSG_DATA.to_le_bytes().to_vec();
    m.extend_from_slice(&[slot, 2, 2, 2]);
    m.extend_from_slice(&p.mac);
    m.push(p.battery);
    m.push(1);
    m.extend_from_slice(&counter.to_le_bytes());
    let b = p.buttons;
    let on = |bit: u32| b & bit != 0;
    let mut b1 = 0u8;
    for (bit, v) in [(LEFT, 0x80), (DOWN, 0x40), (RIGHT, 0x20), (UP, 0x10), (PLUS, 0x08), (R_STK, 0x04), (L_STK, 0x02), (MINUS, 0x01)] {
        if on(bit) {
            b1 |= v;
        }
    }
    let mut b2 = 0u8;
    for (bit, v) in [(Y, 0x80), (B, 0x40), (A, 0x20), (X, 0x10), (R, 0x08), (L, 0x04), (ZR, 0x02), (ZL, 0x01)] {
        if on(bit) {
            b2 |= v;
        }
    }
    m.extend_from_slice(&[b1, b2, on(HOME) as u8, on(CAPT) as u8]);
    let x = |v: u16| ((v as f32 / 4095.0 * 255.0) as i32).clamp(0, 255) as u8;
    let y = |v: u16| (((4095 - v.min(4095)) as f32 / 4095.0 * 255.0) as i32).clamp(0, 255) as u8;
    m.extend_from_slice(&[x(p.raw_left.0), y(p.raw_left.1), x(p.raw_right.0), y(p.raw_right.1)]);
    m.extend_from_slice(&[0; 10]);
    m.push(if on(ZR) { 255 } else { 0 });
    m.push(if on(ZL) { 255 } else { 0 });
    m.extend_from_slice(&[0; 12]);
    m.extend_from_slice(&micros.to_le_bytes());
    for v in p.accel.iter().chain(p.gyro.iter()) {
        m.extend_from_slice(&v.to_le_bytes());
    }
    m
}

impl Server {
    pub fn start() -> Option<Arc<Server>> {
        let sock = UdpSocket::bind(("127.0.0.1", PORT)).ok()?;
        // No read timeout: the listener sleeps until an emulator talks (it woke 4 times a second).
        let id = std::process::id() ^ 0x5049_584C;
        let s = Arc::new(Server { sock, id, counter: AtomicU32::new(0), clients: Mutex::new(HashMap::new()), pads: Mutex::new([None; 4]) });
        let s2 = s.clone();
        std::thread::spawn(move || s2.listen());
        Some(s)
    }

    fn listen(&self) {
        let mut buf = [0u8; 256];
        loop {
            let Ok((n, from)) = self.sock.recv_from(&mut buf) else { continue };
            let p = &buf[..n];
            if n < 20 || &p[0..4] != b"DSUC" {
                continue;
            }
            match u32::from_le_bytes([p[16], p[17], p[18], p[19]]) {
                MSG_VERSION => {
                    let mut m = MSG_VERSION.to_le_bytes().to_vec();
                    m.extend_from_slice(&VERSION.to_le_bytes());
                    m.extend_from_slice(&[0, 0]);
                    let _ = self.sock.send_to(&packet(self.id, &m), from);
                }
                MSG_PORTS if n >= 24 => {
                    let count = i32::from_le_bytes([p[20], p[21], p[22], p[23]]).clamp(0, 4) as usize;
                    let pads = *self.pads.lock().unwrap();
                    for k in 0..count {
                        let slot = p.get(24 + k).copied().unwrap_or(k as u8).min(3);
                        let _ = self.sock.send_to(&packet(self.id, &port_info(slot, pads[slot as usize].as_ref())), from);
                    }
                }
                MSG_DATA => {
                    self.clients.lock().unwrap().insert(from, Instant::now());
                }
                _ => {}
            }
        }
    }

    /// The players' latest state, sent to every emulator that asked in the last 5 s.
    pub fn publish(&self, pads: &[Option<PadData>]) {
        let mut stored = self.pads.lock().unwrap();
        for i in 0..4 {
            stored[i] = pads.get(i).copied().flatten();
        }
        let current = *stored;
        drop(stored);
        let mut clients = self.clients.lock().unwrap();
        clients.retain(|_, t| t.elapsed() < Duration::from_secs(5));
        if clients.is_empty() {
            return;
        }
        let micros = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_micros() as u64).unwrap_or(0);
        for (slot, p) in current.iter().enumerate() {
            let Some(p) = p else { continue };
            let c = self.counter.fetch_add(1, Ordering::Relaxed);
            let pk = packet(self.id, &pad_message(slot as u8, c, p, micros));
            for a in clients.keys() {
                let _ = self.sock.send_to(&pk, a);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn crc_and_sizes() {
        assert_eq!(crc32(b"123456789"), 0xCBF4_3926);
        let m = pad_message(0, 1, &PadData::default(), 0);
        assert_eq!(m.len(), 84);
        let p = packet(7, &m);
        assert_eq!(u16::from_le_bytes([p[6], p[7]]) as usize, p.len() - 16);
    }
}
