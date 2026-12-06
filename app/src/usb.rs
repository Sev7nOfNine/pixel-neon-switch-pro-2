//! The Pro Controller 2 on its USB cable: the start
//! commands go to the vendor interface (MI_01, bulk OUT) through Windows' WinUSB, with the
//! transport byte 0x00 instead of Bluetooth's 0x01; then the reports come on the HID interface:
//! report 0x05 carries the Bluetooth layout (+1 byte), report 0x09 its own (translated here).
//! The WinUSB path finder comes from Steady Pad.

#![cfg(windows)]

use crate::engine::{self, Ctrl, Shared, Writer};
use crate::proto::{self, Kind};
use std::sync::atomic::Ordering;
use std::sync::{Arc, Mutex};
use std::time::Duration;
use windows_sys::core::GUID;
use windows_sys::Win32::Devices::DeviceAndDriverInstallation::*;
use windows_sys::Win32::Devices::Usb::*;
use windows_sys::Win32::Foundation::{CloseHandle, GENERIC_READ, GENERIC_WRITE, HANDLE, INVALID_HANDLE_VALUE};
use windows_sys::Win32::Storage::FileSystem::*;

/// The cable's own address in the list of controllers (a Bluetooth address can't be this).
pub const USB_ADDR: u64 = 0xFFFF_0000_0000_2069;

/// The wired start: init, LEDs, features 0x27 init and enable,
/// then select the common report 0x05.
pub fn start_commands() -> Vec<Vec<u8>> {
    let f = |sub: u8| vec![0x0C, 0x91, 0x00, sub, 0x00, 0x04, 0x00, 0x00, 0x27, 0x00, 0x00, 0x00];
    vec![
        vec![0x03, 0x91, 0x00, 0x0D, 0x00, 0x08, 0x00, 0x00, 0x01, 0x00, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF],
        vec![0x09, 0x91, 0x00, 0x07, 0x00, 0x08, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00],
        f(0x02),
        f(0x04),
        vec![0x03, 0x91, 0x00, 0x0A, 0x00, 0x04, 0x00, 0x00, 0x05, 0x00, 0x00, 0x00],
    ]
}

/// Report 0x09's three button bytes as Switch bits (bits read on Mel's controller in Steady Pad).
fn buttons_09(b3: u8, b4: u8, b5: u8) -> u32 {
    use proto::*;
    let mut v = 0;
    for (byte, bit, sw) in [
        (b3, 0x01, B), (b3, 0x02, A), (b3, 0x04, Y), (b3, 0x08, X), (b3, 0x10, R), (b3, 0x20, ZR), (b3, 0x40, PLUS), (b3, 0x80, R_STK),
        (b4, 0x01, DOWN), (b4, 0x02, RIGHT), (b4, 0x04, LEFT), (b4, 0x08, UP), (b4, 0x10, L), (b4, 0x20, ZL), (b4, 0x40, MINUS), (b4, 0x80, L_STK),
        (b5, 0x01, HOME), (b5, 0x02, CAPT), (b5, 0x04, GR), (b5, 0x08, GL), (b5, 0x10, C),
    ] {
        if byte & bit != 0 {
            v |= sw;
        }
    }
    v
}

/// A USB report as the Bluetooth layout the parser reads (translate_usb_report, line 1188).
pub fn translate(r: &[u8]) -> Option<Vec<u8>> {
    match r.first()? {
        0x05 => {
            let mut b = r[1..].to_vec();
            b.resize(64, 0);
            Some(b)
        }
        0x09 if r.len() >= 12 => {
            let mut b = vec![0u8; 64];
            b[0] = r[1];
            b[4..8].copy_from_slice(&buttons_09(r[3], r[4], r[5]).to_le_bytes());
            b[10..13].copy_from_slice(&r[6..9]);
            b[13..16].copy_from_slice(&r[9..12]);
            let level = ((r[2] >> 2) & 0x0F).min(9) as u16;
            b[31..33].copy_from_slice(&(3100 + level * 110).to_le_bytes());
            Some(b)
        }
        _ => None,
    }
}

const USB_DEVICE: GUID = GUID { data1: 0xA5DCBF10, data2: 0x6530, data3: 0x11D2, data4: [0x90, 0x1F, 0x00, 0xC0, 0x4F, 0xB9, 0x51, 0xED] };

fn parse_guid(s: &str) -> Option<GUID> {
    let h: String = s.chars().filter(|c| c.is_ascii_hexdigit()).collect();
    if h.len() != 32 {
        return None;
    }
    let b = |i: usize, n: usize| u64::from_str_radix(&h[i..i + n], 16).ok();
    let mut d4 = [0u8; 8];
    for (k, x) in d4.iter_mut().enumerate() {
        *x = b(16 + k * 2, 2)? as u8;
    }
    Some(GUID { data1: b(0, 8)? as u32, data2: b(8, 4)? as u16, data3: b(12, 4)? as u16, data4: d4 })
}

/// The interface GUIDs Windows gave the vendor interface (MI_01), from its Device Parameters.
fn winusb_guids() -> Vec<GUID> {
    use windows_sys::Win32::System::Registry::*;
    let wide = |s: &str| s.encode_utf16().chain(std::iter::once(0)).collect::<Vec<u16>>();
    let mut out = Vec::new();
    unsafe {
        let mut hk: HKEY = std::ptr::null_mut();
        if RegOpenKeyExW(HKEY_LOCAL_MACHINE, wide(r"SYSTEM\CurrentControlSet\Enum\USB\VID_057E&PID_2069&MI_01").as_ptr(), 0, KEY_READ, &mut hk) != 0 {
            return out;
        }
        for i in 0.. {
            let mut name = [0u16; 256];
            let mut len = name.len() as u32;
            if RegEnumKeyExW(hk, i, name.as_mut_ptr(), &mut len, std::ptr::null(), std::ptr::null_mut(), std::ptr::null_mut(), std::ptr::null_mut()) != 0 {
                break;
            }
            let sub = format!("{}\\Device Parameters", String::from_utf16_lossy(&name[..len as usize]));
            for value in ["DeviceInterfaceGUID", "DeviceInterfaceGUIDs"] {
                let mut buf = [0u16; 512];
                let mut size = (buf.len() * 2) as u32;
                if RegGetValueW(hk, wide(&sub).as_ptr(), wide(value).as_ptr(), RRF_RT_REG_SZ | RRF_RT_REG_MULTI_SZ, std::ptr::null_mut(), buf.as_mut_ptr() as *mut _, &mut size) == 0 {
                    let text = String::from_utf16_lossy(&buf[..(size as usize / 2)]);
                    out.extend(text.split('\0').filter(|p| !p.is_empty()).filter_map(parse_guid));
                }
            }
        }
        RegCloseKey(hk);
    }
    out
}

fn find_path_in(guid: &GUID) -> Option<Vec<u16>> {
    unsafe {
        let set = SetupDiGetClassDevsW(guid, std::ptr::null(), std::ptr::null_mut(), DIGCF_PRESENT | DIGCF_DEVICEINTERFACE);
        if set as isize == -1 {
            return None;
        }
        let mut found = None;
        for i in 0.. {
            let mut ifd: SP_DEVICE_INTERFACE_DATA = std::mem::zeroed();
            ifd.cbSize = std::mem::size_of::<SP_DEVICE_INTERFACE_DATA>() as u32;
            if SetupDiEnumDeviceInterfaces(set, std::ptr::null(), guid, i, &mut ifd) == 0 {
                break;
            }
            let mut need = 0u32;
            SetupDiGetDeviceInterfaceDetailW(set, &ifd, std::ptr::null_mut(), 0, &mut need, std::ptr::null_mut());
            if need == 0 {
                continue;
            }
            let mut buf = vec![0u8; need as usize + 8];
            let detail = buf.as_mut_ptr() as *mut SP_DEVICE_INTERFACE_DETAIL_DATA_W;
            (*detail).cbSize = std::mem::size_of::<SP_DEVICE_INTERFACE_DETAIL_DATA_W>() as u32;
            if SetupDiGetDeviceInterfaceDetailW(set, &ifd, detail, need, std::ptr::null_mut(), std::ptr::null_mut()) == 0 {
                continue;
            }
            let p = std::ptr::addr_of!((*detail).DevicePath) as *const u16;
            let mut len = 0;
            while *p.add(len) != 0 {
                len += 1;
            }
            let path: Vec<u16> = std::slice::from_raw_parts(p, len + 1).to_vec();
            let s = String::from_utf16_lossy(&path[..len]).to_lowercase();
            if s.contains("vid_057e&pid_2069") && s.contains("mi_01") {
                found = Some(path);
                break;
            }
        }
        SetupDiDestroyDeviceInfoList(set);
        found
    }
}

/// The vendor interface, for commands.
struct Bulk {
    h: HANDLE,
    w: WINUSB_INTERFACE_HANDLE,
    out: u8,
}

unsafe impl Send for Bulk {}
unsafe impl Sync for Bulk {}

impl Drop for Bulk {
    fn drop(&mut self) {
        unsafe {
            WinUsb_Free(self.w);
            CloseHandle(self.h);
        }
    }
}

impl Bulk {
    fn open() -> Option<Bulk> {
        let mut guids = winusb_guids();
        guids.push(USB_DEVICE);
        let path = guids.iter().find_map(find_path_in)?;
        unsafe {
            let h = CreateFileW(path.as_ptr(), GENERIC_READ | GENERIC_WRITE, FILE_SHARE_READ | FILE_SHARE_WRITE, std::ptr::null(), OPEN_EXISTING, FILE_ATTRIBUTE_NORMAL | FILE_FLAG_OVERLAPPED, std::ptr::null_mut());
            if h == INVALID_HANDLE_VALUE {
                return None;
            }
            let mut w: WINUSB_INTERFACE_HANDLE = std::ptr::null_mut();
            if WinUsb_Initialize(h, &mut w) == 0 {
                CloseHandle(h);
                return None;
            }
            // The bulk OUT pipe (0x02 when the scan finds none).
            let mut out = 0x02u8;
            let mut desc: USB_INTERFACE_DESCRIPTOR = std::mem::zeroed();
            if WinUsb_QueryInterfaceSettings(w, 0, &mut desc) != 0 {
                for i in 0..desc.bNumEndpoints {
                    let mut pi: WINUSB_PIPE_INFORMATION = std::mem::zeroed();
                    if WinUsb_QueryPipe(w, 0, i, &mut pi) != 0 && pi.PipeType == UsbdPipeTypeBulk && pi.PipeId & 0x80 == 0 {
                        out = pi.PipeId;
                    }
                }
            }
            Some(Bulk { h, w, out })
        }
    }
    fn write(&self, d: &[u8]) -> bool {
        let mut n = 0u32;
        unsafe { WinUsb_WritePipe(self.w, self.out, d.as_ptr(), d.len() as u32, &mut n, std::ptr::null_mut()) != 0 }
    }
}

struct UsbWriter {
    bulk: Mutex<Option<Bulk>>,
}

impl Writer for UsbWriter {
    fn leds(&self, player: usize) {
        if let Some(b) = self.bulk.lock().unwrap().as_ref() {
            let mut c = vec![0x09, 0x91, 0x00, 0x07, 0x00, 0x08, 0x00, 0x00, proto::LED_PATTERN[player.min(8)], 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00];
            c.truncate(16);
            let _ = b.write(&c);
        }
    }
    // Rumble over the cable goes in HID output report 0x02; its exact framing
    // wasn't read yet, so the cable stays silent for now.
    fn vibrate(&self, _kind: Kind, _counter: u8, _frames: [proto::Vib; 3]) {}
    fn gamecube_rumble(&self, _on: bool) {}
    fn close(&self) {
        *self.bulk.lock().unwrap() = None;
    }
}

/// Set by Windows when a HID device is plugged in (CM_Register_Notification).
static ARRIVED: (Mutex<bool>, std::sync::Condvar) = (Mutex::new(true), std::sync::Condvar::new());

/// GUID_DEVINTERFACE_HID.
const HID_INTERFACE: GUID = GUID::from_u128(0x4d1e55b2_f16f_11cf_88cb_001111000030);

unsafe extern "system" fn on_device(_h: HCMNOTIFICATION, _ctx: *const core::ffi::c_void, action: CM_NOTIFY_ACTION, _data: *const CM_NOTIFY_EVENT_DATA, _size: u32) -> u32 {
    if action == CM_NOTIFY_ACTION_DEVICEINTERFACEARRIVAL {
        *ARRIVED.0.lock().unwrap() = true;
        ARRIVED.1.notify_one();
    }
    0
}

/// Windows tells us when a HID device arrives: no more listing every device each second.
fn watch_arrivals() -> bool {
    unsafe {
        let mut f: CM_NOTIFY_FILTER = std::mem::zeroed();
        f.cbSize = std::mem::size_of::<CM_NOTIFY_FILTER>() as u32;
        f.FilterType = CM_NOTIFY_FILTER_TYPE_DEVICEINTERFACE;
        f.u.DeviceInterface.ClassGuid = HID_INTERFACE;
        let mut h: HCMNOTIFICATION = std::ptr::null_mut();
        // The registration lives as long as the app.
        CM_Register_Notification(&f, std::ptr::null(), Some(on_device), &mut h) == CR_SUCCESS
    }
}

/// Watches for the Pro Controller 2 on a cable, sets it up and reads it until it's unplugged.
/// It used to list every HID device each second (Mel, 06/12/2026: an app at rest must sleep);
/// now it looks only when Windows says something was plugged in, and when WIRED USB is turned on.
pub fn start(sh: Arc<Shared>) {
    std::thread::spawn(move || {
        let Ok(mut api) = hidapi::HidApi::new() else { return };
        let mut said_winusb = false;
        let notified = watch_arrivals();
        let mut was_on = false;
        // After a plug-in, the controller can take a moment to open: a few more looks, a second apart.
        let mut retry = 0u32;
        while !sh.quit.load(Ordering::SeqCst) {
            let plugged = {
                let mut a = ARRIVED.0.lock().unwrap();
                if !*a {
                    let wait = if retry > 0 || !notified { 1 } else { 5 };
                    a = ARRIVED.1.wait_timeout(a, Duration::from_secs(wait)).unwrap().0;
                }
                std::mem::replace(&mut *a, false) || !notified
            };
            let on = sh.st.lock().unwrap().cfg.wired_usb;
            let turned_on = on && !was_on;
            was_on = on;
            if plugged {
                retry = 4;
            }
            if !on || !(retry > 0 || turned_on) {
                continue;
            }
            retry = retry.saturating_sub(1);
            let _ = api.refresh_devices();
            let Some(info) = api.device_list().find(|d| d.vendor_id() == proto::NINTENDO_VID && d.product_id() == proto::PRO2 && d.interface_number() <= 0).cloned() else { continue };
            let Ok(dev) = api.open_path(info.path()) else { continue };
            retry = 0;
            let bulk = Bulk::open();
            match &bulk {
                Some(b) => {
                    for c in start_commands() {
                        let _ = b.write(&c);
                        std::thread::sleep(Duration::from_millis(10));
                    }
                }
                None if !said_winusb => {
                    said_winusb = true;
                    sh.log("PRO CONTROLLER 2 on USB: Windows hasn't opened its command interface (WinUSB); only basic buttons will come.");
                }
                None => {}
            }
            let writer: Arc<dyn Writer> = Arc::new(UsbWriter { bulk: Mutex::new(bulk) });
            {
                let mut st = sh.st.lock().unwrap();
                let mut c = Ctrl::new(USB_ADDR, Kind::Pro2);
                c.serial = "USB".into();
                c.wired = true;
                c.writer = Some(writer);
                st.add_ctrl(c);
                let p = st.player_of(USB_ADDR).map(|i| i + 1).unwrap_or(0);
                st.log_line(format!("PRO CONTROLLER 2 connected by USB as player {p}"));
            }
            sh.repaint();
            let mut buf = [0u8; 64];
            let mut misses = 0;
            while !sh.quit.load(Ordering::SeqCst) {
                match dev.read_timeout(&mut buf, 200) {
                    Ok(n) if n > 0 => {
                        misses = 0;
                        if let Some(b) = translate(&buf[..n]) {
                            let ch = sh.st.lock().unwrap().on_report(USB_ADDR, &b);
                            sh.kick();
                            if ch {
                                sh.repaint();
                            }
                        }
                    }
                    Ok(_) => {
                        misses += 1;
                        if misses > 25 {
                            break;
                        }
                    }
                    Err(_) => break,
                }
            }
            let mut st = sh.st.lock().unwrap();
            st.log_line("PRO CONTROLLER 2 unplugged");
            st.remove_ctrl(USB_ADDR);
            drop(st);
            sh.repaint();
            let _ = engine::short_addr(0);
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn report_09() {
        let mut r = vec![0u8; 64];
        r[0] = 0x09;
        r[3] = 0x02; // A
        r[5] = 0x08; // GL
        r[6..9].copy_from_slice(&[0x00, 0x08, 0x80]);
        let b = translate(&r).unwrap();
        assert_eq!(u32::from_le_bytes([b[4], b[5], b[6], b[7]]), proto::A | proto::GL);
        assert_eq!(&b[10..13], &[0x00, 0x08, 0x80]);
        assert_eq!(start_commands().len(), 5);
    }
}
