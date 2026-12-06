//! The window, in Steady Frame's look: the title line with the themes, the settings, one big
//! Pro Controller 2 (front and back, click a button to give it a job), what the game sees, and
//! the tabs (all buttons, sticks, gyro, general, log).

use crate::actions;
use crate::config::{self, Config, GyroMode, StickMode};
use crate::draw::{self, Look};
use crate::engine::{Shared, Writer};
use crate::model::Btn;
use crate::proto::{self, Input, Kind};
use crate::theme::{self, c, ca, th, FRAME_H};
use crate::vpad::{self, Emu, VState};
use crate::widgets::{self, font, panel, panel_h};
use crate::win;
use eframe::egui::{self, pos2, vec2, Align2, Rect, Sense, Stroke, StrokeKind, Ui};
use std::path::PathBuf;
use std::sync::atomic::Ordering;
use std::sync::Arc;
use std::time::{Duration, Instant};

pub const VERSION: &str = "1.1.0";

#[derive(Clone, Copy, PartialEq, Eq)]
enum Tab {
    Buttons,
    Sticks,
    Gyro,
    General,
    Log,
}

#[derive(Clone)]
struct CtrlView {
    addr: u64,
    kind: Kind,
    input: Input,
    battery: Option<f32>,
    serial: String,
    wired: bool,
    writer: Option<Arc<dyn Writer>>,
}

enum Action {
    Disconnect(u64),
    Buzz(u64),
    CalibrateGyro,
}

pub struct App {
    sh: Arc<Shared>,
    shot: Option<PathBuf>,
    frames: u32,
    shot_requested: bool,
    tab: Tab,
    selected: usize,
    back: bool,
    chosen: Option<Btn>,
    /// The control under the mouse on the drawing last frame, lit on its label too.
    pad_hover: Option<Btn>,
    /// The LATENCY line: the controller's radio and what this app adds, measured live.
    latency: String,
    /// The ALWAYS ON TOP the window was last given.
    applied_top: Option<bool>,
    /// PRESS A KEY: the remap key waiting for a key or mouse button, since when, and whether
    /// everything was let go since the click that started it.
    catching: Option<(String, std::time::Instant, bool)>,
    rename: Option<String>,
    applied_theme: usize,
    applied_scale: i32,
    note: String,
    autostart: bool,
    /// The theme the icons were drawn in.
    icon_theme: usize,
}

/// Started by Windows: the tray icon holds the window until Mel opens it once.
pub static TRAY_BOOT: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

// ---------------------------------------------------------------- the clock icon, without a window
// Near the clock the eframe window is closed for real, as in Pixel Neon Taskbar: a hidden one
// waited forever for a frame and spun a core, and even minimized it drew once a second
// (Mel, 06/12/2026: at rest, 0 %). The icon lives on the main thread; main.rs pumps its messages
// while there is no window and opens a new window when asked.

/// Minimize went to the clock: main.rs keeps the icon instead of quitting.
pub static TO_TRAY: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
/// Asked while there is no window: open one.
pub static OPEN: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
/// Asked while there is no window: leave.
pub static QUIT: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
/// The main thread, woken by a message when OPEN or QUIT is set.
pub static MAIN_TID: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);

thread_local! {
    static TRAY: std::cell::RefCell<Option<tray_icon::TrayIcon>> = const { std::cell::RefCell::new(None) };
}

pub fn tray_exists() -> bool {
    TRAY.with(|t| t.borrow().is_some())
}

/// The window comes forward, or a new one opens (from the icon, the menu or a second start).
pub fn open_window(sh: &Shared) {
    TRAY_BOOT.store(false, Ordering::SeqCst);
    let hwnd = sh.hwnd.load(Ordering::SeqCst);
    if hwnd != 0 {
        win::show_window(hwnd);
    } else {
        OPEN.store(true, Ordering::SeqCst);
        win::wake_thread(MAIN_TID.load(Ordering::SeqCst));
    }
}

/// Quit from the menu or from `--quitter`, with or without a window (settings saved by main.rs).
pub fn quit_app(sh: &Shared) {
    QUIT.store(true, Ordering::SeqCst);
    let ctx = sh.ui_ctx.lock().unwrap().clone();
    match ctx {
        Some(c) => {
            c.send_viewport_cmd(egui::ViewportCommand::Close);
            c.request_repaint();
        }
        None => win::wake_thread(MAIN_TID.load(Ordering::SeqCst)),
    }
}

/// Builds or removes the clock icon (main thread only).
/// Right click: show, disconnect the controller (it goes to sleep), quit (Mel, 05/12/2026).
pub fn tray_sync(want: bool, sh: &Arc<Shared>) {
    if want == tray_exists() {
        return;
    }
    if !want {
        TRAY.with(|t| *t.borrow_mut() = None);
        return;
    }
    let Ok(ic) = tray_icon::Icon::from_rgba(icon_rgba(32), 32, 32) else { return };
    use tray_icon::menu::{Menu, MenuEvent, MenuItem, PredefinedMenuItem};
    let menu = Menu::new();
    let _ = menu.append_items(&[
        &MenuItem::with_id("show", "Show the window", true, None),
        &MenuItem::with_id("disconnect", "Turn off the controller", true, None),
        &PredefinedMenuItem::separator(),
        &MenuItem::with_id("quit", "Quit", true, None),
    ]);
    let sh3 = sh.clone();
    MenuEvent::set_event_handler(Some(move |e: MenuEvent| match e.id.0.as_str() {
        "show" => open_window(&sh3),
        "disconnect" => {
            let mut st = sh3.st.lock().unwrap();
            let addrs: Vec<u64> = st.ctrls.keys().copied().collect();
            for a in addrs {
                st.log_line(format!("{} disconnected from the tray menu", crate::engine::short_addr(a)));
                st.remove_ctrl(a);
            }
            drop(st);
            sh3.kick();
            sh3.repaint();
        }
        "quit" => quit_app(&sh3),
        _ => {}
    }));
    let built = tray_icon::TrayIconBuilder::new().with_tooltip("Pixel Neon Switch Pro 2").with_icon(ic).with_menu(Box::new(menu)).with_menu_on_left_click(false).build();
    if let Ok(t) = built {
        let sh2 = sh.clone();
        tray_icon::TrayIconEvent::set_event_handler(Some(move |e: tray_icon::TrayIconEvent| {
            if let tray_icon::TrayIconEvent::Click { button: tray_icon::MouseButton::Left, button_state: tray_icon::MouseButtonState::Up, .. } | tray_icon::TrayIconEvent::DoubleClick { .. } = e {
                open_window(&sh2);
            }
        }));
        TRAY.with(|c| *c.borrow_mut() = Some(t));
    }
}

/// The icon drawn with magpie (05/12/2026), one per theme in Steady Frame's order, DUO colours.
const ICONS: [&[u8]; 7] = [
    include_bytes!("../assets/icon/themes/expanse.png"),
    include_bytes!("../assets/icon/themes/neon.png"),
    include_bytes!("../assets/icon/themes/lcars.png"),
    include_bytes!("../assets/icon/themes/borg.png"),
    include_bytes!("../assets/icon/themes/slate.png"),
    include_bytes!("../assets/icon/themes/soft.png"),
    include_bytes!("../assets/icon/themes/daylight.png"),
];

/// The window and tray icon: the theme's picture, scaled to `size`.
pub fn icon_rgba(size: u32) -> Vec<u8> {
    match image::load_from_memory(ICONS[theme::index().min(ICONS.len() - 1)]) {
        Ok(img) => img.resize_exact(size, size, image::imageops::FilterType::Lanczos3).to_rgba8().into_raw(),
        Err(_) => old_icon_rgba(size),
    }
}

/// The first hand-drawn icon, kept only in case a picture can't be read.
fn old_icon_rgba(size: u32) -> Vec<u8> {
    let pattern = [
        "................",
        "................",
        "................",
        "..BBBBBBBBBBBB..",
        ".BBBBBBBBBBBBBB.",
        ".BB.BBBBBBBB.PB.",
        ".B...BBBBBB.P.P.",
        ".BB.BBBBBBBB.PB.",
        ".BBBBB.BB.BBBBB.",
        ".BBBB......BBBB.",
        ".BBB........BBB.",
        "..BB........BB..",
        "................",
        "................",
        "................",
        "................",
    ];
    let t = th();
    let mut px = vec![0u8; (size * size * 4) as usize];
    for y in 0..size {
        for x in 0..size {
            let i = ((y * size + x) * 4) as usize;
            let edge = size / 16 + 1;
            let border = x < edge || y < edge || x >= size - edge || y >= size - edge;
            let ch = pattern[(y * 16 / size) as usize].as_bytes()[(x * 16 / size) as usize];
            let col = if border {
                t.frame
            } else if ch == b'B' {
                t.accent
            } else if ch == b'P' {
                t.title
            } else {
                t.bg
            };
            px[i] = (col >> 16) as u8;
            px[i + 1] = (col >> 8) as u8;
            px[i + 2] = col as u8;
            px[i + 3] = 255;
        }
    }
    px
}

fn documents_file() -> PathBuf {
    let base = std::env::var_os("USERPROFILE").map(PathBuf::from).unwrap_or_else(|| PathBuf::from("."));
    base.join("Documents").join("Pixel Neon Switch Pro 2 profiles.json")
}

fn toggle_row<T: PartialEq + Copy>(ui: &mut Ui, value: &mut T, items: &[(T, &str)]) -> bool {
    let t = th();
    let mut changed = false;
    ui.spacing_mut().item_spacing.x = 0.0;
    for (i, (v, label)) in items.iter().enumerate() {
        let sel = *value == *v;
        let g = ui.painter().layout_no_wrap(label.to_string(), theme::body(), c(if sel { t.bg } else { t.text }));
        let (rect, resp) = ui.allocate_exact_size(vec2(g.size().x + 20.0, FRAME_H), Sense::click());
        let fill = if sel {
            c(t.accent)
        } else if resp.hovered() {
            c(t.panel_hi)
        } else {
            c(t.panel)
        };
        let r = match (i, items.len()) {
            (0, 1) => egui::CornerRadius::same(2),
            (0, _) => egui::CornerRadius { nw: 2, sw: 2, ne: 0, se: 0 },
            (k, n) if k == n - 1 => egui::CornerRadius { nw: 0, sw: 0, ne: 2, se: 2 },
            _ => egui::CornerRadius::ZERO,
        };
        ui.painter().rect_filled(rect, r, fill);
        ui.painter().rect_stroke(rect, r, Stroke::new(1.0, c(if sel { t.accent } else { t.border })), StrokeKind::Inside);
        ui.painter().galley(rect.center() - g.size() / 2.0, g, c(t.text));
        if resp.clicked() && !sel {
            *value = *v;
            changed = true;
        }
    }
    ui.spacing_mut().item_spacing.x = 8.0;
    changed
}

fn label(ui: &mut Ui, s: &str) {
    widgets::label(ui, s, th().section);
}

/// The remap key of a control of the drawing ("a", "gl", "l_stk"...).
fn key_of(b: Btn) -> Option<&'static str> {
    let bit = draw::switch_bit_of(b)?;
    proto::REMAPPABLE.iter().find(|r| r.2 == bit).map(|r| r.0)
}

/// A combo with every job a button can have; returns the new value when one is picked.
fn target_combo(ui: &mut Ui, id: impl std::hash::Hash, current: &str, width: f32, ps: bool) -> Option<String> {
    let targets = actions::targets(ps);
    let items: Vec<String> = targets.iter().map(|t| t.1.clone()).collect();
    let found = targets.iter().position(|t| t.0 == current);
    // The box shows the job alone; the open list shows it with its group. A key caught with
    // PRESS A KEY may not be in the list: the box shows its name.
    let shown = match found {
        Some(i) => items[i].split(" · ").last().unwrap_or("DEFAULT").to_string(),
        None => actions::label_of(current),
    };
    widgets::combo(ui, id, &shown, width, &items, found).map(|i| targets[i].0.clone())
}

fn set_remap(cfg: &mut Config, key: &str, value: String) {
    let p = cfg.profile_mut();
    if value == "default" {
        p.remap.remove(key);
    } else {
        p.remap.insert(key.to_string(), value);
    }
}

impl App {
    pub fn new(cc: &eframe::CreationContext<'_>, sh: Arc<Shared>, shot: Option<PathBuf>) -> App {
        theme::load_fonts(&cc.egui_ctx);
        theme::apply(&cc.egui_ctx);
        *sh.ui_ctx.lock().unwrap() = Some(cc.egui_ctx.clone());
        let mut hwnd = 0isize;
        {
            use raw_window_handle::{HasWindowHandle, RawWindowHandle};
            if let Ok(h) = cc.window_handle() {
                if let RawWindowHandle::Win32(w) = h.as_raw() {
                    hwnd = w.hwnd.get();
                }
            }
        }
        sh.hwnd.store(hwnd, Ordering::SeqCst);
        let t = th();
        win::theme_title_bar(hwnd, t.caption, t.frame, t.text, t.light);
        let scale = sh.st.lock().unwrap().cfg.ui_scale;
        cc.egui_ctx.set_zoom_factor(scale as f32 / 100.0);
        if shot.is_some() {
            cc.egui_ctx.style_mut(|s| s.interaction.tooltip_delay = 1.0e9);
        }
        let tab = match std::env::var("PNSP2_TAB").unwrap_or_default().as_str() {
            "sticks" => Tab::Sticks,
            "gyro" => Tab::Gyro,
            "general" => Tab::General,
            "log" => Tab::Log,
            _ => Tab::Buttons,
        };
        let back = std::env::var("PNSP2_VIEW").map(|v| v == "back").unwrap_or(false);
        App {
            sh,
            shot,
            frames: 0,
            shot_requested: false,
            tab,
            selected: 0,
            back,
            // Nothing chosen at start; the screenshot keeps one to show the editor.
            chosen: std::env::var("PNSP2_DEMO").ok().map(|_| if back { Btn::GL } else { Btn::B }),
            pad_hover: None,
            latency: String::new(),
            applied_top: None,
            catching: None,
            rename: None,
            applied_theme: theme::index(),
            applied_scale: scale,
            note: String::new(),
            autostart: win::autostart_on(),
            icon_theme: usize::MAX,
        }
    }

    /// The window and notification icons follow the theme's colours, like Steady Frame's.
    fn refresh_icons(&mut self, ctx: &egui::Context) {
        if self.icon_theme == theme::index() {
            return;
        }
        // The taskbar's big icon needs the window handle: wait for it before marking this theme done.
        let hwnd = self.sh.hwnd.load(Ordering::SeqCst);
        if hwnd == 0 && self.shot.is_none() {
            return;
        }
        self.icon_theme = theme::index();
        win::set_icons(hwnd, ICONS[theme::index().min(ICONS.len() - 1)]);
        ctx.send_viewport_cmd(egui::ViewportCommand::Icon(Some(Arc::new(egui::IconData { rgba: icon_rgba(64), width: 64, height: 64 }))));
        TRAY.with(|t| {
            if let Some(t) = t.borrow().as_ref() {
                if let Ok(ic) = tray_icon::Icon::from_rgba(icon_rgba(32), 32, 32) {
                    let _ = t.set_icon(Some(ic));
                }
            }
        });
    }

    /// Minimized with MINIMIZE TO THE NOTIFICATION AREA on: the window closes for real and only
    /// the icon next to the clock stays; a click on it opens a new window (main.rs).
    fn tray_step(&mut self, ctx: &egui::Context, want: bool) {
        if self.shot.is_some() {
            return;
        }
        tray_sync(want, &self.sh);
        let minimized = ctx.input(|i| i.viewport().minimized).unwrap_or(false);
        if want && minimized && tray_exists() {
            TO_TRAY.store(true, Ordering::SeqCst);
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        }
    }

    fn set_theme(&mut self, ctx: &egui::Context, i: usize) {
        theme::set(i);
        theme::apply(ctx);
        self.applied_theme = i;
        let t = th();
        win::theme_title_bar(self.sh.hwnd.load(Ordering::SeqCst), t.caption, t.frame, t.text, t.light);
    }

    fn screenshot_step(&mut self, ctx: &egui::Context) {
        let Some(path) = self.shot.clone() else { return };
        self.frames += 1;
        ctx.request_repaint();
        if self.frames >= 120 && !self.shot_requested {
            self.shot_requested = true;
            ctx.send_viewport_cmd(egui::ViewportCommand::Screenshot(Default::default()));
        }
        let shot = ctx.input(|i| {
            i.raw.events.iter().find_map(|ev| match ev {
                egui::Event::Screenshot { image, .. } => Some(image.clone()),
                _ => None,
            })
        });
        if let Some(img) = shot {
            let [w, h] = img.size;
            let mut buf = Vec::with_capacity(w * h * 4);
            for p in &img.pixels {
                buf.extend_from_slice(&[p.r(), p.g(), p.b(), 255]);
            }
            if let Some(dir) = path.parent() {
                let _ = std::fs::create_dir_all(dir);
            }
            if let Some(rgba) = image::RgbaImage::from_raw(w as u32, h as u32, buf) {
                let _ = rgba.save(&path);
            }
            std::process::exit(0);
        }
        if self.frames > 900 {
            std::process::exit(2);
        }
    }

    fn top_bar(&mut self, ui: &mut Ui, ctx: &egui::Context, cfg: &mut Config, radio: &str, radio_ok: bool, connecting: usize) {
        let t = th();
        ui.horizontal(|ui| {
            ui.label(egui::RichText::new("PIXEL NEON").font(font(26.0)).color(c(t.title)));
            ui.label(egui::RichText::new("SWITCH PRO 2").font(font(26.0)).color(c(t.accent)));
            ui.add_space(18.0);
            widgets::led(ui, c(if radio_ok { t.ok } else { t.warn }));
            let status = if connecting > 0 { format!("{radio} · CONNECTING") } else { radio.to_string() };
            widgets::label(ui, &status, if radio_ok { t.text } else { t.warn });
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                widgets::dim(ui, &format!("v{VERSION} · Mel & Ada"));
                ui.add_space(10.0);
                let names: Vec<String> = theme::THEMES.iter().map(|t| t.name.to_string()).collect();
                if let Some(i) = widgets::combo(ui, "theme", theme::th().name, 150.0, &names, Some(theme::index())) {
                    cfg.theme = names[i].clone();
                    self.set_theme(ctx, i);
                }
                label(ui, "THEME");
            });
        });
    }

    fn settings_block(&mut self, ui: &mut Ui, cfg: &mut Config) {
        panel(ui, |ui| {
            ui.horizontal(|ui| {
                label(ui, "PROFILE");
                let names: Vec<String> = cfg.profiles.iter().map(|p| p.name.clone()).collect();
                if let Some(rn) = &mut self.rename {
                    let r = ui.add(egui::TextEdit::singleline(rn).desired_width(180.0).font(theme::body()));
                    let done = r.lost_focus() || ui.input(|i| i.key_pressed(egui::Key::Enter));
                    r.request_focus();
                    if done {
                        let n = rn.trim().to_string();
                        if !n.is_empty() {
                            cfg.profile_mut().name = n;
                        }
                        self.rename = None;
                    }
                } else if let Some(i) = widgets::combo(ui, "profile", &cfg.profile().name.clone(), 200.0, &names, Some(cfg.active)) {
                    cfg.active = i;
                }
                if widgets::button(ui, "ADD").clicked() {
                    let mut k = cfg.profiles.len() + 1;
                    while cfg.profiles.iter().any(|p| p.name == format!("Profile {k}")) {
                        k += 1;
                    }
                    cfg.profiles.push(config::Profile::named(&format!("Profile {k}")));
                    cfg.active = cfg.profiles.len() - 1;
                }
                if widgets::button(ui, "RENAME").clicked() {
                    self.rename = Some(cfg.profile().name.clone());
                }
                if widgets::button(ui, "IMPORT").clicked() {
                    let n = config::import_profiles(cfg, &documents_file());
                    self.note = if n > 0 { format!("{n} profile(s) imported from Documents") } else { "No profile file in Documents yet".into() };
                }
                if widgets::button(ui, "EXPORT").clicked() {
                    self.note = if config::export_profiles(cfg, &documents_file()) { "Profiles saved in Documents".into() } else { "Couldn't save the profiles".into() };
                }
                if widgets::button(ui, "RESET").clicked() {
                    let name = cfg.profile().name.clone();
                    *cfg.profile_mut() = config::Profile::named(&name);
                }
                if widgets::button(ui, "DELETE").clicked() && cfg.profiles.len() > 1 {
                    let i = cfg.active;
                    cfg.profiles.remove(i);
                    cfg.fix();
                }
                if !self.note.is_empty() {
                    widgets::dim(ui, &self.note);
                }
            });
            ui.add_space(2.0);
            ui.horizontal(|ui| {
                label(ui, "EMU MODE");
                let p = cfg.profile_mut();
                toggle_row(ui, &mut p.emu, &[(Emu::Xbox360, "XBOX 360"), (Emu::Ps4, "PS4")]);
                let drv = "VIGEMBUS";
                widgets::dim(ui, &format!("· {drv}"));
                ui.add_space(14.0);
                label(ui, "LAYOUT");
                toggle_row(ui, &mut p.layout_xbox, &[(true, "XBOX"), (false, "SWITCH")]);
                ui.add_space(14.0);
                label(ui, "RUMBLE");
                toggle_row(ui, &mut p.rumble_xbox, &[(true, "GAME"), (false, "OFF")]);
                ui.add_space(6.0);
                widgets::slider(ui, &mut p.rumble_strength, 0, 10, 1, 150.0, "STRENGTH", &|v| format!("{v}"));
            });
        });
    }

    fn controller_block(&mut self, ui: &mut Ui, h: f32, players: &[Vec<CtrlView>], actions_out: &mut Vec<Action>, cfg: &Config) {
        let t = th();
        panel_h(ui, h, |ui| {
            let cv = players.get(self.selected).and_then(|p| p.first()).cloned();
            ui.horizontal(|ui| {
                widgets::accent_title(ui, "PRO CONTROLLER 2");
                if players.len() > 1 {
                    for i in 0..players.len() {
                        if widgets::tab(ui, &format!("P{}", i + 1), self.selected == i, false).clicked() {
                            self.selected = i;
                        }
                    }
                }
                ui.add_space(8.0);
                let mut back = self.back;
                if toggle_row(ui, &mut back, &[(false, "FRONT"), (true, "BACK")]) {
                    self.back = back;
                    self.chosen = None;
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    // TURN OFF is always there (Mel, 05/12/2026): it lets go of the controller, which
                    // then falls asleep. Without a controller it waits, greyed.
                    if let Some(cv) = &cv {
                        if widgets::button(ui, "TURN OFF").clicked() {
                            actions_out.push(Action::Disconnect(cv.addr));
                        }
                        if widgets::button(ui, "BUZZ").clicked() {
                            actions_out.push(Action::Buzz(cv.addr));
                        }
                        let (r, _) = ui.allocate_exact_size(vec2(30.0, 14.0), Sense::hover());
                        draw::battery(ui.painter(), r, cv.battery);
                        let (r, _) = ui.allocate_exact_size(vec2(48.0, 14.0), Sense::hover());
                        draw::player_leds(ui.painter(), pos2(r.min.x + 6.0, r.center().y), self.selected + 1);
                        widgets::dim(ui, if cv.wired { "USB" } else { "BLUETOOTH" });
                    } else {
                        ui.add_enabled_ui(false, |ui| {
                            let _ = widgets::button(ui, "TURN OFF");
                        });
                        widgets::dim(ui, "not connected");
                    }
                });
            });
            let avail = ui.available_size();
            let (area, resp) = ui.allocate_exact_size(avail, Sense::click());
            let p = ui.painter_at(area);
            p.rect_filled(area, 2.0, c(t.graph));
            p.rect_stroke(area, 2.0, Stroke::new(1.0, c(t.border)), StrokeKind::Inside);
            let pointer = ui.ctx().input(|i| i.pointer.hover_pos()).filter(|q| area.contains(*q));
            let look = if cv.is_some() { Look::live() } else { Look::ghost() };
            // Steady Pad's layout without its lines (Mel, 05/12/2026): the controller in the
            // middle, one label per control around it, name and job. The mouse on a label lights
            // its button, the mouse on a button lights its label.
            let label_w = 150.0;
            let below_h = if self.back { 18.0 } else { 70.0 };
            let pad_rect = Rect::from_min_max(pos2(area.min.x + label_w + 24.0, area.min.y + 12.0), pos2(area.max.x - label_w - 24.0, area.max.y - below_h - 26.0));
            let ps = matches!(cfg.profile().emu, Emu::Ps4);
            let mut left: Vec<(Btn, egui::Pos2)> = Vec::new();
            let mut right: Vec<(Btn, egui::Pos2)> = Vec::new();
            let mut below: Vec<(Btn, egui::Pos2)> = Vec::new();
            for (b, at) in draw::anchors(pad_rect, self.back) {
                if !matches!(b, Btn::Up | Btn::LS | Btn::RS) && key_of(b).is_none() {
                    continue;
                }
                if matches!(b, Btn::Down | Btn::Left | Btn::Right) {
                    continue;
                }
                if !self.back && matches!(b, Btn::Back | Btn::Capture | Btn::Chat | Btn::Guide | Btn::Start) {
                    below.push((b, at));
                } else if at.x < pad_rect.center().x {
                    left.push((b, at));
                } else {
                    right.push((b, at));
                }
            }
            left.sort_by(|x, y| x.1.y.partial_cmp(&y.1.y).unwrap());
            right.sort_by(|x, y| x.1.y.partial_cmp(&y.1.y).unwrap());
            // MINUS left of CAPTURE, PLUS right of HOME (Mel, 05/12/2026).
            let rank = |b: Btn| [Btn::Back, Btn::Capture, Btn::Chat, Btn::Guide, Btn::Start].iter().position(|x| *x == b).unwrap_or(9);
            below.sort_by_key(|x| rank(x.0));
            let job = |k: &str| -> (String, bool) {
                match cfg.profile().remap.get(k).map(|v| v.as_str()) {
                    Some("none") => ("OFF".into(), true),
                    Some(v) => (actions::label_of(v), true),
                    None => match actions::mode_default(k, ps) {
                        Some(d) => (actions::label_of(d), false),
                        None => ("—".into(), false),
                    },
                }
            };
            let mut rects: Vec<(Btn, Rect)> = Vec::new();
            let rows = left.len().max(right.len()).max(1) as f32;
            let lh = ((area.height() - 16.0 - below_h) / rows).min(50.0);
            let top = area.min.y + 8.0 + ((area.height() - 16.0 - below_h) - lh * rows).max(0.0) / 2.0;
            for (i, (b, _)) in left.iter().enumerate() {
                rects.push((*b, Rect::from_min_size(pos2(area.min.x + 8.0, top + i as f32 * lh), vec2(label_w, lh - 6.0))));
            }
            for (i, (b, _)) in right.iter().enumerate() {
                rects.push((*b, Rect::from_min_size(pos2(area.max.x - 8.0 - label_w, top + i as f32 * lh), vec2(label_w, lh - 6.0))));
            }
            let bw = 150.0f32.min((area.width() - 40.0) / below.len().max(1) as f32);
            let bx = area.center().x - bw * below.len() as f32 / 2.0;
            for (i, (b, _)) in below.iter().enumerate() {
                rects.push((*b, Rect::from_min_size(pos2(bx + i as f32 * bw + 3.0, area.max.y - below_h), vec2(bw - 6.0, 44.0))));
            }
            let on_label = pointer.and_then(|pp| rects.iter().find(|r| r.1.contains(pp)).map(|r| r.0));
            let hovered = draw::pro2(&p, pad_rect, cv.as_ref().map(|c| &c.input), &look, self.back, self.chosen, pointer, on_label);
            let lit = |b: Btn| -> bool {
                cv.as_ref()
                    .map(|c| {
                        let group: &[Btn] = if b == Btn::Up { &[Btn::Up, Btn::Down, Btn::Left, Btn::Right] } else { std::slice::from_ref(&b) };
                        group.iter().any(|g| draw::switch_bit_of(*g).map(|bit| c.input.buttons & bit != 0).unwrap_or(false))
                    })
                    .unwrap_or(false)
            };
            for (b, r) in &rects {
                let (name, text, set) = match b {
                    Btn::Up => {
                        let ds: Vec<String> = ["up", "down", "left", "right"].iter().map(|k| job(k)).filter(|j| j.1).map(|j| j.0).collect();
                        ("D-PAD".to_string(), if ds.is_empty() { "—".to_string() } else { ds.join(" · ") }, !ds.is_empty())
                    }
                    b => {
                        let k = key_of(*b).unwrap_or("");
                        let n = proto::REMAPPABLE.iter().find(|x| x.0 == k).map(|x| x.1).unwrap_or("?");
                        let (j, set) = job(k);
                        (n.to_string(), j, set)
                    }
                };
                let sel = self.chosen == Some(*b) || (*b == Btn::Up && matches!(self.chosen, Some(Btn::Down | Btn::Left | Btn::Right)));
                let hov = on_label == Some(*b) || self.pad_hover == Some(*b) || (*b == Btn::Up && matches!(self.pad_hover, Some(Btn::Down | Btn::Left | Btn::Right)));
                let on = lit(*b);
                // Pressed: the theme's highlight (NEON: pink). Chosen: only a slightly brighter box.
                p.rect_filled(*r, 3.0, if on { ca(t.press, 70) } else if sel { c(t.panel_act) } else if hov { c(t.panel_hi) } else { c(t.panel) });
                p.rect_stroke(*r, 3.0, Stroke::new(1.0, if on { c(t.press) } else if hov { c(t.glow) } else { c(t.border) }), StrokeKind::Inside);
                p.text(pos2(r.min.x + 6.0, r.min.y + 4.0), Align2::LEFT_TOP, &name, font(11.0), c(if sel { t.text } else { t.dim }));
                let mut shown = text.clone();
                let mut base: Vec<char> = text.chars().collect();
                while base.len() > 2 && ui.painter().layout_no_wrap(shown.clone(), font(14.0), c(t.text)).size().x > r.width() - 12.0 {
                    base.pop();
                    shown = format!("{}…", base.iter().collect::<String>().trim_end());
                }
                p.text(pos2(r.min.x + 6.0, r.max.y - 4.0), Align2::LEFT_BOTTOM, shown, font(14.0), c(if set { t.check } else { t.dim }));
            }
            self.pad_hover = hovered;
            if resp.clicked() {
                let pick = on_label.or(hovered);
                if let Some(b) = pick.filter(|b| key_of(*b).is_some() || *b == Btn::Up) {
                    self.chosen = Some(b);
                    self.catching = None;
                }
            }
            if hovered.is_some() || on_label.is_some() {
                ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
            }
            let hint = if cv.is_none() {
                "Hold the small sync button of the controller, press a button if it's paired, or plug its cable."
            } else if self.back {
                "The back: ZL, ZR, GL and GR. Click one to give it a job."
            } else {
                "Click a button or its label to give it a job. BACK shows ZL, ZR, GL and GR."
            };
            p.text(pos2(area.center().x, area.max.y - 14.0), Align2::CENTER_CENTER, hint, font(13.0), c(t.dim));
        });
    }

    fn job_block(&mut self, ui: &mut Ui, h: f32, cfg: &mut Config, outs: &[VState], vstatus: &[String], has: bool, log: &[String]) {
        let t = th();
        panel_h(ui, h, |ui| {
            widgets::accent_title(ui, "BUTTON");
            let key = self.chosen.and_then(key_of);
            match key {
                Some(k) => {
                    let lab = proto::REMAPPABLE.iter().find(|r| r.0 == k).map(|r| r.1).unwrap_or("?");
                    ui.label(egui::RichText::new(lab).font(font(30.0)).color(c(t.title)));
                    // The d-pad has one label: its four directions are picked here.
                    if let Some(Btn::Up | Btn::Down | Btn::Left | Btn::Right) = self.chosen {
                        let mut d = self.chosen.unwrap_or(Btn::Up);
                        ui.horizontal(|ui| {
                            label(ui, "D-PAD");
                            if toggle_row(ui, &mut d, &[(Btn::Up, "UP"), (Btn::Down, "DOWN"), (Btn::Left, "LEFT"), (Btn::Right, "RIGHT")]) {
                                self.chosen = Some(d);
                                self.catching = None;
                            }
                        });
                    }
                    let k = self.chosen.and_then(key_of).unwrap_or(k);
                    let cur = cfg.profile().remap.get(k).cloned().unwrap_or_else(|| "default".into());
                    ui.horizontal(|ui| {
                        label(ui, "DOES");
                        let w = ui.available_width() - 130.0;
                        let ps = matches!(cfg.profile().emu, Emu::Ps4);
                        if let Some(v) = target_combo(ui, ("job", k), &cur, w, ps) {
                            set_remap(cfg, k, v);
                            self.catching = None;
                        }
                        // PRESS A KEY, like reWASD: the next key or mouse button becomes the job.
                        let waiting = self.catching.as_ref().map(|c| c.0 == k).unwrap_or(false);
                        if widgets::button(ui, if waiting { "CANCEL" } else { "PRESS A KEY" }).clicked() {
                            self.catching = if waiting { None } else { Some((k.to_string(), std::time::Instant::now(), false)) };
                        }
                    });
                    if let Some((ck, since, free)) = self.catching.clone() {
                        if ck == k {
                            let held = win::held_vks();
                            if !free {
                                // Wait until the click on PRESS A KEY is let go.
                                if held.is_empty() {
                                    self.catching = Some((ck, since, true));
                                }
                            } else if let Some(vk) = held.first() {
                                set_remap(cfg, k, actions::value_of_vk(*vk));
                                self.catching = None;
                            } else if since.elapsed().as_secs() >= 10 {
                                self.catching = None;
                            }
                            if self.catching.is_some() {
                                widgets::label(ui, "Press a key or a mouse button… (10 s)", t.check);
                                ui.ctx().request_repaint();
                            }
                        }
                    }
                    let ps = matches!(cfg.profile().emu, Emu::Ps4);
                    let own = actions::mode_default(k, ps).map(|d| actions::targets_all().into_iter().find(|t| t.0 == d).map(|t| t.1).unwrap_or_default());
                    let own_text = own.map(|o| format!("Its own job in this mode: {o}."));
                    let note = match cur.as_str() {
                        "default" if own_text.is_some() => own_text.clone().unwrap_or_default(),
                        "default" => "Its own job: the game sees it as usual.".to_string(),
                        "none" => "Turned off.".to_string(),
                        v if proto::REMAPPABLE.iter().any(|r| r.0 == v) => "The game sees another button.".to_string(),
                        v => format!("Windows gets: {}", actions::label_of(v)),
                    };
                    widgets::dim(ui, &note);
                }
                None => {
                    widgets::dim(ui, "Click a button on the controller.");
                }
            }
            ui.add_space(6.0);
            widgets::separator(ui);
            ui.add_space(4.0);
            let o = outs.get(self.selected).copied().filter(|_| has).unwrap_or_default();
            ui.horizontal(|ui| {
                label(ui, "GAME SEES");
                if let Some(s) = vstatus.get(self.selected).filter(|_| has) {
                    widgets::dim(ui, s);
                }
            });
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = vec2(4.0, 4.0);
                let names = [
                    (vpad::XB_A, "A"), (vpad::XB_B, "B"), (vpad::XB_X, "X"), (vpad::XB_Y, "Y"), (vpad::XB_LB, "LB"), (vpad::XB_RB, "RB"),
                    (vpad::XB_BACK, "BACK"), (vpad::XB_START, "START"), (vpad::XB_GUIDE, "GUIDE"), (vpad::XB_LS, "LS"), (vpad::XB_RS, "RS"),
                    (vpad::XB_UP, "UP"), (vpad::XB_DOWN, "DOWN"), (vpad::XB_LEFT, "LEFT"), (vpad::XB_RIGHT, "RIGHT"),
                ];
                for (m, n) in names {
                    let on = o.buttons & m != 0;
                    let g = ui.painter().layout_no_wrap(n.to_string(), font(12.0), c(if on { t.bg } else { t.dim }));
                    let (r, _) = ui.allocate_exact_size(vec2(g.size().x + 8.0, 18.0), Sense::hover());
                    if on {
                        ui.painter().rect_filled(r, 2.0, c(t.accent));
                    } else {
                        ui.painter().rect_stroke(r, 2.0, Stroke::new(1.0, c(t.border_lt)), StrokeKind::Inside);
                    }
                    ui.painter().galley(r.center() - g.size() / 2.0, g, c(t.text));
                }
            });
            ui.horizontal(|ui| {
                label(ui, "STICKS");
                widgets::dim(ui, &format!("L {:+.2} {:+.2}  R {:+.2} {:+.2}", o.lx, o.ly, o.rx, o.ry));
            });
            ui.horizontal(|ui| {
                label(ui, "TRIGGERS");
                for v in [o.lt, o.rt] {
                    let (r, _) = ui.allocate_exact_size(vec2(56.0, 12.0), Sense::hover());
                    ui.painter().rect_stroke(r, 2.0, Stroke::new(1.0, c(t.border)), StrokeKind::Inside);
                    let f = Rect::from_min_size(r.min, vec2(r.width() * v as f32 / 255.0, r.height()));
                    ui.painter().rect_filled(f, 2.0, ca(t.accent, 200));
                }
            });
            ui.horizontal(|ui| {
                label(ui, "LATENCY");
                widgets::dim(ui, &self.latency);
            });
            ui.horizontal(|ui| {
                label(ui, "LAST");
                let mut last = log.last().cloned().unwrap_or_default();
                let room = ui.available_width() - 10.0;
                if widgets::text_width(ui, &last) > room {
                    while !last.is_empty() && widgets::text_width(ui, &format!("{last}…")) > room {
                        last.pop();
                    }
                    last.push('…');
                }
                widgets::dim(ui, &last);
            });
        });
    }

    fn buttons_tab(&mut self, ui: &mut Ui, cfg: &mut Config) {
        let groups: [(&str, &[usize]); 5] = [
            ("SHOULDERS", &[0, 1, 2, 3]),
            ("SYSTEM", &[4, 5, 6, 7, 8]),
            ("FACE", &[9, 10, 11, 12]),
            ("D-PAD", &[13, 14, 15, 16]),
            ("CLICKS · BACK", &[17, 18, 19, 20]),
        ];
        egui::Grid::new("mapgrid").num_columns(2).spacing(vec2(14.0, 6.0)).show(ui, |ui| {
            for (title, idx) in groups {
                label(ui, title);
                ui.horizontal(|ui| {
                    for &i in idx {
                        let (key, lab, _) = proto::REMAPPABLE[i];
                        let cur = cfg.profile().remap.get(key).cloned().unwrap_or_else(|| "default".into());
                        widgets::label(ui, lab, th().text);
                        let ps = matches!(cfg.profile().emu, Emu::Ps4);
                        if let Some(v) = target_combo(ui, ("map", key), &cur, 170.0, ps) {
                            set_remap(cfg, key, v);
                        }
                        ui.add_space(6.0);
                    }
                });
                ui.end_row();
            }
        });
    }

    fn sticks_tab(&mut self, ui: &mut Ui, cfg: &mut Config) {
        let p = cfg.profile_mut();
        let items: Vec<String> = StickMode::ALL.iter().map(|m| m.label().to_string()).collect();
        ui.horizontal(|ui| {
            label(ui, "L JOYSTICK");
            let i = StickMode::ALL.iter().position(|m| *m == p.left_stick).unwrap_or(0);
            if let Some(n) = widgets::combo(ui, "lstick", &items[i], 150.0, &items, Some(i)) {
                p.left_stick = StickMode::ALL[n];
            }
            ui.add_space(20.0);
            label(ui, "R JOYSTICK");
            let i = StickMode::ALL.iter().position(|m| *m == p.right_stick).unwrap_or(0);
            if let Some(n) = widgets::combo(ui, "rstick", &items[i], 150.0, &items, Some(i)) {
                p.right_stick = StickMode::ALL[n];
            }
        });
        ui.add_space(6.0);
        ui.horizontal(|ui| {
            label(ui, "DEADZONE");
            widgets::slider(ui, &mut p.deadzone[0][0], 0, 50, 1, 180.0, "LEFT", &|v| format!("{v} %"));
            widgets::slider(ui, &mut p.deadzone[0][1], 0, 50, 1, 180.0, "RIGHT", &|v| format!("{v} %"));
        });
    }

    fn gyro_tab(&mut self, ui: &mut Ui, cfg: &mut Config, cemu_on: bool, calibrating: bool, actions_out: &mut Vec<Action>) {
        ui.columns(2, |cols| {
            let ui = &mut cols[0];
            widgets::accent_title(ui, "GYRO MOUSE");
            let p = cfg.profile_mut();
            ui.horizontal(|ui| {
                label(ui, "MODE");
                toggle_row(ui, &mut p.gyro_mode, &[(GyroMode::Off, "OFF"), (GyroMode::Hold, "HOLD"), (GyroMode::Always, "ALWAYS")]);
            });
            if p.gyro_mode == GyroMode::Hold {
                ui.horizontal(|ui| {
                    label(ui, "HOLD");
                    let items: Vec<String> = proto::REMAPPABLE.iter().take(21).map(|r| r.1.to_string()).collect();
                    let i = proto::REMAPPABLE.iter().position(|r| r.0 == p.gyro_button).unwrap_or(0);
                    if let Some(n) = widgets::combo(ui, "gyrobtn", &items[i.min(items.len() - 1)], 150.0, &items, Some(i)) {
                        p.gyro_button = proto::REMAPPABLE[n].0.to_string();
                    }
                });
            }
            ui.horizontal(|ui| {
                label(ui, "SENSITIVITY");
                widgets::slider(ui, &mut p.gyro_sens, 1, 200, 1, 200.0, "", &|v| format!("{:.1}", v as f32 / 10.0));
            });
            ui.horizontal(|ui| {
                widgets::checkbox(ui, &mut p.gyro_invert_x, "INVERT X");
                widgets::checkbox(ui, &mut p.gyro_invert_y, "INVERT Y");
            });
            let ui = &mut cols[1];
            widgets::accent_title(ui, "CALIBRATION");
            ui.horizontal(|ui| {
                if widgets::button(ui, if calibrating { "CALIBRATING…" } else { "CALIBRATE GYRO" }).clicked() && !calibrating {
                    actions_out.push(Action::CalibrateGyro);
                }
                widgets::dim(ui, "Lay the controller flat and still.");
            });
            let b = cfg.gyro_bias;
            widgets::dim(ui, &format!("Resting offset: {:.0} · {:.0} · {:.0}", b[0], b[1], b[2]));
            ui.add_space(6.0);
            widgets::accent_title(ui, "CEMUHOOK");
            widgets::checkbox(ui, &mut cfg.cemuhook, "MOTION FOR EMULATORS (DSU)");
            widgets::dim(ui, if cemu_on { "Listening on 127.0.0.1 port 26760." } else { "Off." });
        });
    }

    fn general_tab(&mut self, ui: &mut Ui, cfg: &mut Config, known: &[(String, String)]) {
        ui.columns(2, |cols| {
            let ui = &mut cols[0];
            widgets::checkbox(ui, &mut cfg.wired_usb, "READ THE CONTROLLER ON ITS USB CABLE TOO");
            ui.horizontal(|ui| {
                label(ui, "AUTO DISCONNECT");
                toggle_row(ui, &mut cfg.auto_disconnect, &[(config::AutoOff::Off, "OFF"), (config::AutoOff::Inactive, "INACTIVE"), (config::AutoOff::Absolute, "ABSOLUTE")]);
            });
            ui.horizontal(|ui| {
                label(ui, "AFTER");
                widgets::slider(ui, &mut cfg.auto_days, 0, 30, 1, 90.0, "DAY", &|v| format!("{v}"));
                widgets::slider(ui, &mut cfg.auto_hours, 0, 23, 1, 90.0, "HOUR", &|v| format!("{v}"));
                widgets::slider(ui, &mut cfg.auto_minutes, 0, 59, 1, 110.0, "MINUTE", &|v| format!("{v}"));
            });
            widgets::dim(ui, match cfg.auto_disconnect {
                config::AutoOff::Off => "The controller stays connected.",
                config::AutoOff::Inactive => "Let go after this long without touching it.",
                config::AutoOff::Absolute => "Let go this long after it connected.",
            });
            widgets::checkbox(ui, &mut cfg.hide_real, "HIDE THE REAL CONTROLLER FROM GAMES (HIDHIDE)");
            widgets::checkbox(ui, &mut cfg.tray, "MINIMIZE TO THE NOTIFICATION AREA");
            let mut a = self.autostart;
            if widgets::checkbox(ui, &mut a, "OPEN WITH WINDOWS").clicked() && self.shot.is_none() && win::set_autostart(a) {
                self.autostart = a;
            }
            widgets::checkbox(ui, &mut cfg.always_on_top, "ALWAYS ON TOP");
            ui.horizontal(|ui| {
                label(ui, "UI SCALE");
                widgets::slider(ui, &mut cfg.ui_scale, 75, 150, 5, 160.0, "", &|v| format!("{v} %"));
            });
            let ui = &mut cols[1];
            widgets::accent_title(ui, "CONTROLLERS PAIRED TO THIS PC");
            if known.is_empty() {
                widgets::dim(ui, "None yet. Hold the sync button on the controller to pair it.");
            }
            egui::ScrollArea::vertical().id_salt("known").max_height(150.0).show(ui, |ui| {
                for (a, n) in known {
                    ui.horizontal(|ui| {
                        widgets::label(ui, n, th().text);
                        widgets::dim(ui, a);
                    });
                }
            });
        });
    }

    fn log_tab(&mut self, ui: &mut Ui, log: &[String]) {
        egui::ScrollArea::vertical().id_salt("log").stick_to_bottom(true).auto_shrink([false, false]).show(ui, |ui| {
            for l in log {
                ui.label(egui::RichText::new(l).font(font(13.0)).color(c(th().dim)));
            }
        });
    }
}

impl eframe::App for App {
    fn clear_color(&self, _visuals: &egui::Visuals) -> [f32; 4] {
        let col = c(th().bg);
        [col.r() as f32 / 255.0, col.g() as f32 / 255.0, col.b() as f32 / 255.0, 1.0]
    }

    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        // PNSP2_FPS=1: how many frames the window draws, written to the log every 5 s.
        if std::env::var_os("PNSP2_FPS").is_some() {
            static FPS: std::sync::OnceLock<std::sync::Mutex<(Instant, u32)>> = std::sync::OnceLock::new();
            let mut f = FPS.get_or_init(|| std::sync::Mutex::new((Instant::now(), 0))).lock().unwrap();
            f.1 += 1;
            if f.0.elapsed() >= Duration::from_secs(5) {
                let min = ctx.input(|i| i.viewport().minimized);
                self.sh.log(format!("fps: {} frames in 5 s, minimized={min:?}", f.1));
                *f = (Instant::now(), 0);
            }
        }
        self.screenshot_step(ctx);
        if theme::index() != self.applied_theme {
            let i = theme::index();
            self.set_theme(ctx, i);
        }
        let (cfg0, players, outs, vstatus, log, radio, radio_ok, connecting, cemu_on, calibrating) = {
            let st = self.sh.st.lock().unwrap();
            self.latency = match (crate::engine::Latency::stats(&st.lat.radio), crate::engine::Latency::stats(&st.lat.app)) {
                (Some((r, rd)), Some((a, ad))) => format!("RADIO {r:.1} ms ±{rd:.1} ({:.0} Hz) · APP +{a:.2} ms ±{ad:.2}", 1000.0 / r.max(0.1)),
                _ => "—".to_string(),
            };
            let players: Vec<Vec<CtrlView>> = st
                .players
                .iter()
                .map(|p| {
                    p.ctrls
                        .iter()
                        .filter_map(|a| st.ctrls.get(a))
                        .map(|c| CtrlView { addr: c.addr, kind: c.kind, input: c.input, battery: c.battery, serial: c.serial.clone(), wired: c.wired, writer: c.writer.clone() })
                        .collect()
                })
                .collect();
            (
                st.cfg.clone(),
                players,
                st.out.clone(),
                st.vpad_status.clone(),
                st.log.iter().cloned().collect::<Vec<_>>(),
                st.radio.clone(),
                st.radio_ok,
                st.connecting.len(),
                st.cemuhook_on,
                st.gyro_cal_until.is_some(),
            )
        };
        if self.selected >= players.len() {
            self.selected = 0;
        }
        let has = self.selected < players.len();
        let mut cfg = cfg0.clone();
        let known: Vec<(String, String)> = cfg.known.iter().map(|(a, n)| (a.clone(), n.clone())).collect();
        let mut acts = Vec::new();
        let t = th();
        egui::CentralPanel::default().frame(egui::Frame::new().fill(c(t.bg)).inner_margin(egui::Margin::same(12))).show(ctx, |ui| {
            self.top_bar(ui, ctx, &mut cfg, &radio, radio_ok, connecting);
            ui.add_space(2.0);
            self.settings_block(ui, &mut cfg);
            let total = ui.available_height();
            let mid_h = (total * 0.6).max(320.0);
            ui.horizontal_top(|ui| {
                let w = ui.available_width();
                let down = egui::Layout::top_down(egui::Align::Min);
                ui.allocate_ui_with_layout(vec2(w * 0.63, mid_h), down, |ui| {
                    self.controller_block(ui, mid_h, &players, &mut acts, &cfg);
                });
                ui.allocate_ui_with_layout(vec2(ui.available_width(), mid_h), down, |ui| {
                    self.job_block(ui, mid_h, &mut cfg, &outs, &vstatus, has, &log);
                });
            });
            panel(ui, |ui| {
                ui.horizontal(|ui| {
                    for (tb, name) in [(Tab::Buttons, "ALL BUTTONS"), (Tab::Sticks, "STICKS"), (Tab::Gyro, "GYRO"), (Tab::General, "GENERAL"), (Tab::Log, "LOG")] {
                        if widgets::tab(ui, name, self.tab == tb, false).clicked() {
                            self.tab = tb;
                        }
                    }
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        widgets::dim(ui, &format!("PROFILE · {}", cfg.profile().name));
                    });
                });
                ui.add_space(4.0);
                widgets::separator(ui);
                ui.add_space(6.0);
                let h = ui.available_height().max(120.0);
                egui::ScrollArea::vertical().id_salt("tabarea").max_height(h).auto_shrink([false, false]).show(ui, |ui| match self.tab {
                    Tab::Buttons => self.buttons_tab(ui, &mut cfg),
                    Tab::Sticks => self.sticks_tab(ui, &mut cfg),
                    Tab::Gyro => self.gyro_tab(ui, &mut cfg, cemu_on, calibrating, &mut acts),
                    Tab::General => self.general_tab(ui, &mut cfg, &known),
                    Tab::Log => self.log_tab(ui, &log),
                });
            });
        });
        self.refresh_icons(ctx);
        if self.applied_top != Some(cfg.always_on_top) && self.shot.is_none() {
            self.applied_top = Some(cfg.always_on_top);
            ctx.send_viewport_cmd(egui::ViewportCommand::WindowLevel(if cfg.always_on_top { egui::WindowLevel::AlwaysOnTop } else { egui::WindowLevel::Normal }));
        }
        // At Windows start the app waits next to the clock even if minimize goes to the taskbar.
        self.tray_step(ctx, cfg.tray || TRAY_BOOT.load(Ordering::SeqCst));
        if cfg.ui_scale != self.applied_scale {
            self.applied_scale = cfg.ui_scale;
            ctx.set_zoom_factor(cfg.ui_scale as f32 / 100.0);
        }
        let changed = cfg != cfg0;
        if changed || !acts.is_empty() {
            let mut st = self.sh.st.lock().unwrap();
            if changed {
                st.cfg = cfg;
                st.dirty_cfg = true;
            }
            for a in acts {
                match a {
                    Action::Disconnect(addr) => {
                        st.log_line(format!("{} disconnected from the window", crate::engine::short_addr(addr)));
                        st.remove_ctrl(addr);
                    }
                    Action::Buzz(addr) => {
                        if let Some(cv) = players.iter().flatten().find(|c| c.addr == addr) {
                            if let Some(w) = &cv.writer {
                                #[cfg(windows)]
                                crate::ble::buzz(w, cv.kind);
                                let _ = (w, &cv.serial);
                            }
                        }
                    }
                    Action::CalibrateGyro => {
                        st.gyro_cal_until = Some(Instant::now() + Duration::from_millis(1500));
                        st.gyro_cal_sum = ([0.0; 3], 0);
                        st.log_line("Calibrating the gyro: keep the controller still…");
                    }
                }
            }
        }
        // The engine sleeps without a controller: a change of settings wakes it.
        if changed {
            self.sh.kick();
        }
        // Minimized or next to the clock, nobody looks: one frame a second is enough.
        let away = ctx.input(|i| i.viewport().minimized).unwrap_or(false);
        ctx.request_repaint_after(Duration::from_millis(if away { 1000 } else { 250 }));
    }
}
