//! The Bluetooth LE side, through Windows' own Bluetooth (WinRT):
//! listen to advertisements, connect, run the start sequence, read the stick
//! calibration, turn the inputs on, light the player LEDs, and send rumble.

#![cfg(windows)]

use crate::engine::{self, Ctrl, Shared, Writer};
use crate::proto::{self, Kind, StickCal};
use std::sync::atomic::{AtomicU8, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::time::Duration;
use windows::core::GUID;
use windows::Devices::Bluetooth::Advertisement::{BluetoothLEAdvertisementReceivedEventArgs, BluetoothLEAdvertisementWatcher, BluetoothLEScanningMode};
use windows::Devices::Bluetooth::GenericAttributeProfile::{
    GattCharacteristic, GattCharacteristicProperties, GattClientCharacteristicConfigurationDescriptorValue, GattCommunicationStatus, GattDeviceService, GattSession, GattValueChangedEventArgs, GattWriteOption,
};
use windows::Devices::Bluetooth::{BluetoothAdapter, BluetoothCacheMode, BluetoothConnectionStatus, BluetoothLEDevice};
use windows::Foundation::TypedEventHandler;
use windows::Storage::Streams::{DataReader, DataWriter, IBuffer};

/// How long a command waits for the controller's answer.
const COMMAND_TIMEOUT_MS: u64 = 2000;

fn guid(s: &str) -> GUID {
    GUID::from_u128(u128::from_str_radix(&s.replace('-', ""), 16).unwrap_or(0))
}

fn read_buf(b: &IBuffer) -> windows::core::Result<Vec<u8>> {
    let n = b.Length()? as usize;
    let r = DataReader::FromBuffer(b)?;
    let mut v = vec![0u8; n];
    r.ReadBytes(&mut v)?;
    Ok(v)
}

fn make_buf(d: &[u8]) -> windows::core::Result<IBuffer> {
    let w = DataWriter::new()?;
    w.WriteBytes(d)?;
    w.DetachBuffer()
}

struct Chan {
    ch: GattCharacteristic,
    no_response: bool,
}

impl Chan {
    fn new(ch: GattCharacteristic) -> Chan {
        let props = ch.CharacteristicProperties().unwrap_or(GattCharacteristicProperties::None);
        let no_response = (props.0 & GattCharacteristicProperties::WriteWithoutResponse.0) != 0;
        Chan { ch, no_response }
    }
    fn write(&self, d: &[u8]) -> bool {
        let Ok(buf) = make_buf(d) else { return false };
        let opt = if self.no_response { GattWriteOption::WriteWithoutResponse } else { GattWriteOption::WriteWithResponse };
        match self.ch.WriteValueWithOptionAsync(&buf, opt) {
            Ok(op) => matches!(op.join(), Ok(GattCommunicationStatus::Success)),
            Err(_) => false,
        }
    }
}

/// A connected controller's link: the command channel (with its answers) and the rumble channel.
pub struct Link {
    device: BluetoothLEDevice,
    _session: Option<GattSession>,
    _service: GattDeviceService,
    cmd: Chan,
    vib: Option<Chan>,
    answer: Arc<(Mutex<Option<Vec<u8>>>, Condvar)>,
    expected: Arc<AtomicU8>,
    busy: Mutex<()>,
    kind: Kind,
}

// The WinRT objects held here are agile: Windows lets any thread use them.
unsafe impl Send for Link {}
unsafe impl Sync for Link {}

impl Link {
    /// Sends a command and waits for its answer (2 s at most).
    fn command(&self, d: &[u8]) -> Option<Vec<u8>> {
        let _g = self.busy.lock().unwrap();
        let id = d[0];
        {
            let mut a = self.answer.0.lock().unwrap();
            *a = None;
        }
        self.expected.store(id, Ordering::SeqCst);
        if !self.cmd.write(d) {
            return None;
        }
        let (m, cv) = &*self.answer;
        let a = m.lock().unwrap();
        let (a, _) = cv.wait_timeout_while(a, Duration::from_millis(COMMAND_TIMEOUT_MS), |a| a.is_none()).unwrap();
        let buf = a.clone()?;
        proto::answer(id, &buf).map(|x| x.to_vec())
    }

    fn read_memory(&self, len: u8, addr: u32) -> Option<Vec<u8>> {
        let data = self.command(&proto::read_memory(len, addr))?;
        proto::memory_bytes(len, addr, &data)
    }
}

impl Writer for Link {
    fn leds(&self, player: usize) {
        let _ = self.command(&proto::set_leds(player));
    }
    fn vibrate(&self, kind: Kind, counter: u8, frames: [proto::Vib; 3]) {
        if let Some(v) = &self.vib {
            let _ = v.write(&proto::vibration_packet(kind, counter, frames));
        }
    }
    fn gamecube_rumble(&self, on: bool) {
        let _ = self.cmd.write(&proto::gamecube_rumble(on));
    }
    /// Really lets the controller go: the session no
    /// longer keeps the link up, so the controller can turn itself off.
    fn close(&self) {
        if let Some(s) = &self._session {
            let _ = s.SetMaintainConnection(false);
            let _ = s.Close();
        }
        let _ = self._service.Close();
        let _ = self.device.Close();
    }
}

/// This PC's Bluetooth address (pairing writes it into the controller), 0 without a radio.
fn host_address() -> u64 {
    BluetoothAdapter::GetDefaultAsync().and_then(|op| op.join()).and_then(|a| a.BluetoothAddress()).unwrap_or(0)
}

pub fn start(sh: Arc<Shared>) {
    std::thread::spawn(move || {
        let host = host_address();
        {
            let mut st = sh.st.lock().unwrap();
            if host == 0 {
                st.radio = "NO BLUETOOTH RADIO".into();
                st.radio_ok = false;
                st.log_line("No Bluetooth radio found. Plug in a Bluetooth adapter.");
                return;
            }
            st.radio = "SYSTEM BLE · READY".into();
            st.radio_ok = true;
            st.log_line(format!("Bluetooth radio {} ready", engine::short_addr(host)));
            st.log_line("Press a button on a paired controller, or hold the sync button on a new one.");
        }
        sh.repaint();
        let watcher = match BluetoothLEAdvertisementWatcher::new() {
            Ok(w) => w,
            Err(e) => {
                sh.log(format!("Bluetooth listening failed: {e}"));
                return;
            }
        };
        let _ = watcher.SetScanningMode(BluetoothLEScanningMode::Active);
        // Only Nintendo's adverts reach the app: Windows drops the phones, watches and the rest
        // before waking us (the same test the handler makes, done by the radio stack).
        if let Ok(md) = windows::Devices::Bluetooth::Advertisement::BluetoothLEManufacturerData::new() {
            let _ = md.SetCompanyId(proto::NINTENDO_COMPANY);
            let list = watcher.AdvertisementFilter().and_then(|f| f.Advertisement()).and_then(|a| a.ManufacturerData());
            if let Ok(list) = list {
                let _ = list.Append(&md);
            }
        }
        let sh2 = sh.clone();
        let handler = TypedEventHandler::<BluetoothLEAdvertisementWatcher, BluetoothLEAdvertisementReceivedEventArgs>::new(move |_, args| {
            let Some(args) = args.as_ref() else { return Ok(()) };
            let addr = args.BluetoothAddress()?;
            let list = args.Advertisement()?.ManufacturerData()?;
            for md in list {
                if md.CompanyId()? != proto::NINTENDO_COMPANY {
                    continue;
                }
                let data = read_buf(&md.Data()?)?;
                let Some(adv) = proto::parse_advert(&data) else { continue };
                on_advert(&sh2, addr, adv, host);
            }
            Ok(())
        });
        if watcher.Received(&handler).is_err() || watcher.Start().is_err() {
            let mut st = sh.st.lock().unwrap();
            st.radio = "BLUETOOTH OFF".into();
            st.radio_ok = false;
            st.log_line("Bluetooth is off or busy. Turn it on in Windows settings.");
            return;
        }
        while !sh.quit.load(Ordering::SeqCst) {
            std::thread::sleep(Duration::from_millis(250));
        }
        let _ = watcher.Stop();
    });
}

fn on_advert(sh: &Arc<Shared>, addr: u64, adv: proto::Advert, host: u64) {
    let Some(kind) = Kind::from_pid(adv.pid) else { return };
    // Only the Pro Controller 2 for now (Mel, 05/12/2026); the Joy-Con 2 and the GameCube
    // controller come later.
    if kind != Kind::Pro2 {
        return;
    }
    {
        let mut st = sh.st.lock().unwrap();
        if st.ctrls.contains_key(&addr) || st.connecting.contains(&addr) {
            return;
        }
        if st.resting.get(&addr).map(|t| std::time::Instant::now() < *t).unwrap_or(false) {
            return;
        }
        if st.players.len() >= proto::MAX_PLAYERS && !kind.is_joycon() {
            return;
        }
        let pairing = adv.host == 0;
        if !pairing && adv.host != host {
            // Paired to another console or PC: leave it alone.
            return;
        }
        st.connecting.push(addr);
        st.log_line(format!("{} {} found, {}", kind.name(), engine::short_addr(addr), if pairing { "pairing…" } else { "connecting…" }));
    }
    sh.repaint();
    let sh = sh.clone();
    std::thread::spawn(move || {
        let r = connect(&sh, addr, kind, adv.host == 0, host);
        let mut st = sh.st.lock().unwrap();
        st.connecting.retain(|a| *a != addr);
        if let Err(e) = r {
            st.log_line(format!("{} {}: {e}", kind.name(), engine::short_addr(addr)));
        }
        drop(st);
        sh.repaint();
    });
}

fn e(w: &'static str) -> impl Fn(windows::core::Error) -> String {
    move |x: windows::core::Error| format!("{w} ({})", x.message())
}

fn connect(sh: &Arc<Shared>, addr: u64, kind: Kind, pairing: bool, host: u64) -> Result<(), String> {
    let device = BluetoothLEDevice::FromBluetoothAddressAsync(addr).and_then(|o| o.join()).map_err(e("can't reach it"))?;
    let session = device.BluetoothDeviceId().and_then(|id| GattSession::FromDeviceIdAsync(&id)).and_then(|o| o.join()).ok();
    if let Some(s) = &session {
        let _ = s.SetMaintainConnection(true);
    }
    // Ask Windows for the fast connection (ThroughputOptimized, Windows 11 22H2 and later).
    // Without it Windows talks to the controller every ~50 ms.
    let fast = windows::Devices::Bluetooth::BluetoothLEPreferredConnectionParameters::ThroughputOptimized()
        .and_then(|p| device.RequestPreferredConnectionParameters(&p))
        .ok();
    {
        let status = fast.as_ref().and_then(|r| r.Status().ok()).map(|s| format!("{s:?}")).unwrap_or_else(|| "not available".into());
        sh.st.lock().unwrap().log_line(format!("{} fast connection: {status}", engine::short_addr(addr)));
    }
    // The controller's service, from the cache first (winrt_cached_services), then from the device.
    let mut service = None;
    for mode in [BluetoothCacheMode::Cached, BluetoothCacheMode::Uncached] {
        if let Ok(r) = device.GetGattServicesForUuidWithCacheModeAsync(guid(proto::SERVICE), mode).and_then(|o| o.join()) {
            if r.Status() == Ok(GattCommunicationStatus::Success) {
                if let Ok(list) = r.Services() {
                    if list.Size().unwrap_or(0) > 0 {
                        service = list.GetAt(0).ok();
                        break;
                    }
                }
            }
        }
    }
    let service = service.ok_or("not a Switch 2 controller (no SW2 service)")?;
    let mut chars: Vec<(u16, GUID, u32, GattCharacteristic)> = Vec::new();
    for mode in [BluetoothCacheMode::Cached, BluetoothCacheMode::Uncached] {
        if let Ok(r) = service.GetCharacteristicsWithCacheModeAsync(mode).and_then(|o| o.join()) {
            if let Ok(list) = r.Characteristics() {
                for ch in list {
                    let h = ch.AttributeHandle().unwrap_or(0);
                    let u = ch.Uuid().unwrap_or_default();
                    let p = ch.CharacteristicProperties().map(|p| p.0).unwrap_or(0);
                    chars.push((h, u, p, ch));
                }
            }
        }
        if !chars.is_empty() {
            break;
        }
    }
    if chars.is_empty() {
        return Err("no characteristics".into());
    }
    chars.sort_by_key(|c| c.0);
    let wr = GattCharacteristicProperties::Write.0 | GattCharacteristicProperties::WriteWithoutResponse.0;
    let nt = GattCharacteristicProperties::Notify.0;
    let writable: Vec<&(u16, GUID, u32, GattCharacteristic)> = chars.iter().filter(|c| c.2 & wr != 0).collect();
    let notify: Vec<&(u16, GUID, u32, GattCharacteristic)> = chars.iter().filter(|c| c.2 & nt != 0).collect();
    let by_uuid = |u: &str| chars.iter().find(|c| c.1 == guid(u)).map(|c| c.3.clone());
    // Commands: the second writable characteristic by handle, answers on the third notifying one.
    let cmd_w = writable.get(1).or(writable.first()).map(|c| c.3.clone()).or_else(|| by_uuid(proto::COMMAND_WRITE)).ok_or("no command channel")?;
    let cmd_r = notify.get(2).or(notify.last()).map(|c| c.3.clone()).or_else(|| by_uuid(proto::COMMAND_RESPONSE)).ok_or("no answer channel")?;
    let input = by_uuid(proto::INPUT_REPORT).ok_or("no input channel")?;
    let vib = kind.vibration_uuid().and_then(by_uuid).map(Chan::new);

    let answer: Arc<(Mutex<Option<Vec<u8>>>, Condvar)> = Arc::new((Mutex::new(None), Condvar::new()));
    let expected = Arc::new(AtomicU8::new(0));
    {
        let (a, x) = (answer.clone(), expected.clone());
        cmd_r
            .ValueChanged(&TypedEventHandler::<GattCharacteristic, GattValueChangedEventArgs>::new(move |_, args| {
                let Some(args) = args.as_ref() else { return Ok(()) };
                let d = read_buf(&args.CharacteristicValue()?)?;
                if d.first() == Some(&x.load(Ordering::SeqCst)) {
                    *a.0.lock().unwrap() = Some(d);
                    a.1.notify_all();
                }
                Ok(())
            }))
            .map_err(e("answers"))?;
    }
    let mut ok = false;
    for _ in 0..3 {
        if let Ok(op) = cmd_r.WriteClientCharacteristicConfigurationDescriptorAsync(GattClientCharacteristicConfigurationDescriptorValue::Notify) {
            if op.join() == Ok(GattCommunicationStatus::Success) {
                ok = true;
                break;
            }
        }
        std::thread::sleep(Duration::from_millis(500));
    }
    if !ok {
        return Err("the controller didn't open its answer channel".into());
    }
    let link = Arc::new(Link { device: device.clone(), _session: session, _service: service, cmd: Chan::new(cmd_w), vib, answer, expected, busy: Mutex::new(()), kind });

    // The start sequence: three failures in a row stop it.
    let mut fails = 0;
    for (id, sub, data) in proto::init_commands(kind) {
        if link.command(&proto::command(id, sub, &data)).is_some() {
            fails = 0;
        } else {
            fails += 1;
            if fails >= 3 {
                return Err(format!("start sequence stopped at {id:02x}:{sub:02x}"));
            }
        }
    }
    if pairing && host != 0 {
        for c in proto::pair_commands(host) {
            let _ = link.command(&c);
        }
        sh.log(format!("{} {} paired to this PC", kind.name(), engine::short_addr(addr)));
    }
    // Controller info: the serial number and the product id it really is.
    let mut serial = String::new();
    let mut kind = kind;
    if let Some(info) = link.read_memory(0x40, proto::ADDR_INFO) {
        if info.len() >= 22 {
            serial = String::from_utf8_lossy(&info[2..16]).trim_matches(char::from(0)).trim().to_string();
            if let Some(k) = Kind::from_pid(u16::from_le_bytes([info[20], info[21]])) {
                kind = k;
            }
        }
    }
    if matches!(kind, Kind::GameCube | Kind::JoyConL | Kind::JoyConR) {
        let _ = link.cmd.write(&proto::INPUT_MODE);
    }
    // Stick calibration: the user's if there is one, the factory's otherwise.
    let key = engine::short_addr(addr);
    let cached = sh.st.lock().unwrap().cfg.calib.get(&key).copied();
    let cal = match cached {
        Some(c) => c,
        None => {
            let mut read = |i: usize| -> Option<StickCal> {
                let mut d = link.read_memory(0x0b, proto::CAL_USER[i])?;
                if d.len() >= 3 && d[0] == 0xFF && d[1] == 0xFF && d[2] == 0xFF {
                    d = link.read_memory(0x0b, proto::CAL_FACTORY[i])?;
                }
                StickCal::parse(&d)
            };
            let fallback = if kind == Kind::GameCube { StickCal::gamecube() } else { StickCal::default() };
            let c1 = read(0).unwrap_or(fallback);
            let c = match kind {
                Kind::JoyConL => [c1, StickCal::default()],
                Kind::JoyConR => [StickCal::default(), c1],
                _ => [c1, read(1).unwrap_or(fallback)],
            };
            let mut st = sh.st.lock().unwrap();
            st.cfg.calib.insert(key.clone(), c);
            st.dirty_cfg = true;
            c
        }
    };
    // The controller joins a player before its inputs start.
    {
        let mut st = sh.st.lock().unwrap();
        let mut c = Ctrl::new(addr, kind);
        c.serial = serial;
        c.cal = cal;
        c.writer = Some(link.clone());
        st.cfg.known.insert(key.clone(), kind.name().to_string());
        st.dirty_cfg = true;
        st.add_ctrl(c);
        let p = st.player_of(addr).map(|i| i + 1).unwrap_or(0);
        st.log_line(format!("{} {} connected as player {p}", kind.name(), key));
    }
    sh.repaint();
    {
        let sh2 = sh.clone();
        input
            .ValueChanged(&TypedEventHandler::<GattCharacteristic, GattValueChangedEventArgs>::new(move |_, args| {
                let Some(args) = args.as_ref() else { return Ok(()) };
                let d = read_buf(&args.CharacteristicValue()?)?;
                let changed = sh2.st.lock().unwrap().on_report(addr, &d);
                sh2.kick();
                if changed {
                    sh2.repaint();
                }
                Ok(())
            }))
            .map_err(e("inputs"))?;
    }
    let notify_ok = input.WriteClientCharacteristicConfigurationDescriptorAsync(GattClientCharacteristicConfigurationDescriptorValue::Notify).and_then(|o| o.join());
    if notify_ok != Ok(GattCommunicationStatus::Success) {
        sh.st.lock().unwrap().remove_ctrl(addr);
        return Err("the controller didn't start sending its buttons".into());
    }
    if kind == Kind::GameCube {
        let [init, enable] = proto::features(0x27);
        let _ = link.command(&init);
        let _ = link.cmd.write(&[0x11, 0x91, 0x01, 0x03, 0x00, 0x00, 0x00, 0x00]);
        std::thread::sleep(Duration::from_millis(50));
        let _ = link.cmd.write(&proto::command(0x0a, 0x08, &[0x01, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0x35, 0x00, 0x46, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00]));
        let _ = link.command(&enable);
    }
    {
        let st = sh.st.lock().unwrap();
        st.update_leds();
    }
    // Disconnection: the controller leaves its player.
    {
        let sh2 = sh.clone();
        let _ = device.ConnectionStatusChanged(&TypedEventHandler::<BluetoothLEDevice, windows::core::IInspectable>::new(move |d, _| {
            if let Some(d) = d.as_ref() {
                if d.ConnectionStatus()? == BluetoothConnectionStatus::Disconnected {
                    let mut st = sh2.st.lock().unwrap();
                    if st.ctrls.contains_key(&addr) {
                        st.log_line(format!("{} disconnected", engine::short_addr(addr)));
                        st.remove_ctrl(addr);
                    }
                    drop(st);
                    forget(addr);
                    let st = sh2.st.lock().unwrap();
                    drop(st);
                    sh2.repaint();
                }
            }
            Ok(())
        }));
    }
    // The connection buzz.
    if kind != Kind::GameCube {
        let [thump, click] = proto::connect_buzz();
        link.vibrate(kind, 1, [thump; 3]);
        std::thread::sleep(Duration::from_millis(200));
        link.vibrate(kind, 2, [proto::Vib::default(); 3]);
        std::thread::sleep(Duration::from_millis(10));
        link.vibrate(kind, 3, [click; 3]);
        std::thread::sleep(Duration::from_millis(120));
        link.vibrate(kind, 4, [proto::Vib::default(); 3]);
    }
    let _ = link.kind;
    // Keep the device, its session and the input channel alive while connected: dropped, WinRT
    // stops the buttons after the first report and lets the link go (05/12/2026).
    KEEP.lock().unwrap().insert(addr, (device, None, input, fast));
    Ok(())
}

/// The Bluetooth objects of each connected controller, held until it disconnects.
type Kept = (BluetoothLEDevice, Option<GattSession>, GattCharacteristic, Option<windows::Devices::Bluetooth::BluetoothLEPreferredConnectionParametersRequest>);
static KEEP: std::sync::LazyLock<Mutex<std::collections::HashMap<u64, Kept>>> = std::sync::LazyLock::new(|| Mutex::new(std::collections::HashMap::new()));

/// Lets a controller's Bluetooth objects go (disconnected, or removed from the window).
pub fn forget(addr: u64) {
    KEEP.lock().unwrap().remove(&addr);
}

/// `--probe-ble <seconds>`: lists the Switch 2 controllers heard on the radio, connects to none.
pub fn probe(secs: u64) -> Vec<String> {
    let host = host_address();
    let out = Arc::new(Mutex::new(vec![format!("radio {}", if host == 0 { "missing".to_string() } else { engine::short_addr(host) })]));
    let Ok(watcher) = BluetoothLEAdvertisementWatcher::new() else { return vec!["watcher failed".into()] };
    let _ = watcher.SetScanningMode(BluetoothLEScanningMode::Active);
    let o = out.clone();
    let seen = Arc::new(Mutex::new(std::collections::BTreeSet::new()));
    // Every device heard at all, to tell a silent radio from a silent controller.
    let all = Arc::new(Mutex::new(std::collections::BTreeSet::new()));
    let all2 = all.clone();
    let handler = TypedEventHandler::<BluetoothLEAdvertisementWatcher, BluetoothLEAdvertisementReceivedEventArgs>::new(move |_, args| {
        let Some(args) = args.as_ref() else { return Ok(()) };
        let addr = args.BluetoothAddress()?;
        all2.lock().unwrap().insert(addr);
        for md in args.Advertisement()?.ManufacturerData()? {
            if md.CompanyId()? != proto::NINTENDO_COMPANY {
                continue;
            }
            let data = read_buf(&md.Data()?)?;
            if let Some(a) = proto::parse_advert(&data) {
                if seen.lock().unwrap().insert(addr) {
                    let who = if a.host == 0 { "pairing mode".to_string() } else if a.host == host { "paired to this PC".to_string() } else { format!("paired to {}", engine::short_addr(a.host)) };
                    let name = Kind::from_pid(a.pid).map(|k| k.name()).unwrap_or("?");
                    o.lock().unwrap().push(format!("{} {name}: {who}", engine::short_addr(addr)));
                }
            }
        }
        Ok(())
    });
    if watcher.Received(&handler).is_err() || watcher.Start().is_err() {
        return vec!["Bluetooth is off or busy".into()];
    }
    std::thread::sleep(Duration::from_secs(secs));
    let _ = watcher.Stop();
    let mut v = out.lock().unwrap().clone();
    v.push(format!("{} BLE devices heard in all", all.lock().unwrap().len()));
    v
}

/// A short buzz on demand (the window's BUZZ button).
pub fn buzz(w: &Arc<dyn Writer>, kind: Kind) {
    let w = w.clone();
    std::thread::spawn(move || {
        if kind == Kind::GameCube {
            w.gamecube_rumble(true);
            std::thread::sleep(Duration::from_millis(250));
            w.gamecube_rumble(false);
            return;
        }
        let [thump, _] = proto::connect_buzz();
        w.vibrate(kind, 7, [thump; 3]);
        std::thread::sleep(Duration::from_millis(250));
        w.vibrate(kind, 8, [proto::Vib::default(); 3]);
    });
}
