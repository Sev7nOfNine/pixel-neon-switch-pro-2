#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
//! Pixel Neon Switch Pro 2: the Switch 2 controllers (Joy-Con 2, Pro Controller 2, NSO GameCube)
//! on Windows over Bluetooth, as virtual Xbox 360 or DualShock 4 pads, in Steady Frame's neon look.
//! `--screenshot <file.png>` draws about 120 frames, saves the window and exits.

mod actions;
#[cfg(windows)]
mod ble;
mod cemu;
mod config;
mod draw;
mod engine;
mod hidhide;
mod model;
mod pad_art;
mod proto;
mod theme;
#[cfg(windows)]
mod usb;
mod ui;
mod vpad;
mod widgets;
mod win;

use eframe::egui;
use std::path::PathBuf;

fn main() -> eframe::Result<()> {
    let mut shot: Option<PathBuf> = None;
    let mut args = std::env::args().skip(1);
    while let Some(a) = args.next() {
        if a == "--screenshot" {
            shot = args.next().map(PathBuf::from);
        }
    }
    let headless = shot.is_some();

    // --probe-ble <seconds> <log>: writes the Switch 2 controllers the radio hears; connects to none.
    let argv: Vec<String> = std::env::args().collect();
    if let Some(i) = argv.iter().position(|a| a == "--probe-ble") {
        let secs: u64 = argv.get(i + 1).and_then(|s| s.parse().ok()).unwrap_or(10);
        let path = argv.get(i + 2).cloned().unwrap_or_else(|| "ble-probe.log".into());
        #[cfg(windows)]
        let lines = ble::probe(secs);
        #[cfg(not(windows))]
        let lines: Vec<String> = vec!["Windows only".into()];
        let _ = std::fs::write(&path, lines.join("\n") + "\n");
        return Ok(());
    }

    // For the installer: --quitter closes a running copy (settings saved, controllers let go),
    // --autostart-on / --autostart-off set the start with Windows for the user who runs it.
    if argv.iter().any(|a| a == "--quitter") {
        win::close_running("Pixel Neon Switch Pro 2");
        return Ok(());
    }
    if argv.iter().any(|a| a == "--autostart-on") {
        win::set_autostart(true);
        return Ok(());
    }
    if argv.iter().any(|a| a == "--autostart-off") {
        win::set_autostart(false);
        return Ok(());
    }

    // One window at a time: two would fight over the same controllers.
    if !headless && !win::first_instance() {
        return Ok(());
    }

    // The picture shows a fresh start: it never reads or writes the saved settings, never
    // listens to Bluetooth and never plugs in a virtual controller.
    let cfg = if headless { config::Config::default() } else { config::load() };
    theme::set_by_name(&cfg.theme);
    if headless {
        if let Ok(t) = std::env::var("PNSP2_THEME") {
            theme::set_by_name(&t);
        }
    }
    let scale = cfg.ui_scale as f32 / 100.0;
    // START MINIMIZED only when Windows starts the app at login (--autostart in the Run key);
    // a double click always opens the window (Mel, 05/12/2026).
    // The lab's rule (05/12/2026): started by Windows, always hidden near the clock, never open.
    // --autostart is the flag of the first builds, still understood.
    let by_windows = argv.iter().any(|a| a == "--tray" || a == "--autostart");
    let minimized = by_windows && !headless;
    ui::TRAY_BOOT.store(minimized, std::sync::atomic::Ordering::SeqCst);
    // An older Run entry has no --autostart: write it again with the flag and this exe's path.
    if !headless && win::autostart_on() {
        win::set_autostart(true);
    }
    let sh = engine::Shared::new(cfg, headless);
    if headless && std::env::var("PNSP2_DEMO").is_ok() {
        engine::add_demo(&mut sh.st.lock().unwrap());
    }
    engine::start(sh.clone());
    #[cfg(windows)]
    if !headless {
        ble::start(sh.clone());
        usb::start(sh.clone());
    }
    if headless {
        let mut st = sh.st.lock().unwrap();
        st.radio = "SYSTEM BLE · READY".into();
        st.radio_ok = true;
        st.log_line("Press a button on a paired controller, or hold the sync button on a new one.");
    }

    let mut vb = egui::ViewportBuilder::default()
        .with_title("Pixel Neon Switch Pro 2")
        .with_inner_size([1400.0 * scale, 920.0 * scale])
        .with_min_inner_size([1180.0, 760.0])
        .with_icon(egui::IconData { rgba: ui::icon_rgba(64), width: 64, height: 64 });
    if headless {
        // Never steal focus during a check; on Windows, stay behind the other windows too.
        vb = vb.with_active(false);
        #[cfg(windows)]
        {
            vb = vb.with_window_level(egui::WindowLevel::AlwaysOnBottom);
        }
    }
    use std::sync::atomic::Ordering::SeqCst;
    // The clock icon lives on this thread for the whole run; the window comes and goes
    // (ui.rs, "the clock icon, without a window"). Near the clock: no window at all, 0 %.
    ui::MAIN_TID.store(win::current_thread_id(), SeqCst);
    if !headless {
        ui::tray_sync(sh.st.lock().unwrap().cfg.tray || minimized, &sh);
        // --quitter from the installer, and a second start asking for the window.
        let sh3 = sh.clone();
        std::thread::spawn(move || {
            if win::wait_for_quit_request() {
                ui::quit_app(&sh3);
            }
        });
        let sh4 = sh.clone();
        std::thread::spawn(move || {
            while win::wait_for_show_request() {
                ui::open_window(&sh4);
            }
        });
    }
    // Started by Windows: no window until Mel asks for it (only if the icon is really there).
    let mut open_now = !(minimized && ui::tray_exists());
    let mut r = Ok(());
    loop {
        if open_now {
            // 4x multisampling: the thin neon lines of the controllers stay smooth.
            let options = eframe::NativeOptions { viewport: vb.clone(), multisampling: 4, ..Default::default() };
            let (sh2, shot2) = (sh.clone(), shot.clone());
            r = eframe::run_native("Pixel Neon Switch Pro 2", options, Box::new(move |cc| Ok(Box::new(ui::App::new(cc, sh2, shot2)))));
            // The window is gone: nobody to repaint.
            *sh.ui_ctx.lock().unwrap() = None;
            sh.hwnd.store(0, SeqCst);
        }
        if headless || r.is_err() || ui::QUIT.load(SeqCst) {
            break;
        }
        // The close button quits, like Steady Frame (Mel, 05/12/2026). Only minimize keeps the icon.
        if open_now && !ui::TO_TRAY.swap(false, SeqCst) {
            break;
        }
        if !ui::tray_exists() {
            break;
        }
        win::pump_messages_until(|| ui::OPEN.load(SeqCst) || ui::QUIT.load(SeqCst));
        if ui::QUIT.load(SeqCst) {
            break;
        }
        ui::OPEN.store(false, SeqCst);
        open_now = true;
    }
    ui::tray_sync(false, &sh);
    sh.quit.store(true, std::sync::atomic::Ordering::SeqCst);
    let st = sh.st.lock().unwrap();
    if !headless {
        config::save(&st.cfg);
    }
    for c in st.ctrls.values() {
        if let Some(w) = &c.writer {
            w.close();
        }
    }
    r
}
