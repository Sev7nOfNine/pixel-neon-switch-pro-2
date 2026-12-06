<p align="center">
  <img src="docs/switch-neon.png" alt="Pixel Neon Switch Pro 2" width="100%">
</p>

<h1 align="center">Pixel Neon Switch Pro 2</h1>

<p align="center">
  <b>Play wireless with your Nintendo Switch 2 Pro Controller on PC, over Bluetooth.</b><br>
  Over USB, Steam already handles it well. Without the cable, this app does it.
</p>

<p align="center">
  <a href="https://github.com/Pixel-Neon-Lab/pixel-neon-switch-pro-2/releases/latest"><img alt="Download" src="https://img.shields.io/github/v/release/Pixel-Neon-Lab/pixel-neon-switch-pro-2?label=download&color=ff4fd8"></a>
  <img alt="Windows 10 / 11" src="https://img.shields.io/badge/Windows-10%20%2F%2011-3de0d0">
  <img alt="Bluetooth LE" src="https://img.shields.io/badge/Bluetooth-LE-3de0d0">
  <img alt="Rust" src="https://img.shields.io/badge/made%20with-Rust-b77cff">
  <a href="LICENSE"><img alt="License: GPL-3.0" src="https://img.shields.io/badge/license-GPL--3.0-ffb347"></a>
</p>

---

## What it does

The Switch 2 Pro Controller speaks Bluetooth Low Energy, and Windows games don't understand it on their own.
Pixel Neon Switch Pro 2 connects to the controller wirelessly, reads its buttons, sticks and gyroscope,
and shows it to your games as a **virtual Xbox 360 or PS4 (DualShock 4) controller** through ViGEmBus.
Every game that supports a gamepad just works, with rumble coming back to the controller.

## Highlights

- **Wireless first**: pair once over Bluetooth, then just press a button on the controller to play.
- **Seen by games as an Xbox 360 or PS4 controller** (ViGEmBus), with rumble.
- **Remap every button**, including GL, GR and C: to another button, nothing, a keyboard key (PRESS A KEY catches any key), a mouse click, media keys, Windows shortcuts, or the PS4 touchpad.
- **Profiles**: keep one per game, switch from the window or with a button, import and export them.
- **Sticks**: a deadzone for each stick, send either stick to the left or right virtual stick, or turn it off.
- **Gyro mouse**: aim with the controller's gyroscope, held on a button or always on.
- **Cemuhook (DSU) server** for emulators that read motion (Cemu, Dolphin and friends).
- **HidHide support**: hide the real controller from games so they only see the virtual one.
- **Auto disconnect** after a while without input, so the controller can sleep.
- **Live latency readout**: what the radio delivers and what the app adds.
- **Seven themes**: NEON, EXPANSE, LCARS, BORG, SLATE, SOFT and DAYLIGHT, each with its own icon.
- **Lives near the clock**: minimize hides it in the notification area, a click on the icon brings it back, right click to disconnect the controller or quit. It can start with Windows, hidden.

## Screenshots

<p align="center">
  <img src="docs/switch-neon-settings.png" alt="NEON theme, general settings" width="100%">
</p>

<table>
  <tr>
    <td><img src="docs/switch-expanse.png" alt="EXPANSE theme"></td>
    <td><img src="docs/switch-lcars.png" alt="LCARS theme"></td>
  </tr>
  <tr>
    <td><img src="docs/switch-borg.png" alt="BORG theme"></td>
    <td><img src="docs/switch-slate.png" alt="SLATE theme"></td>
  </tr>
  <tr>
    <td><img src="docs/switch-soft.png" alt="SOFT theme"></td>
    <td><img src="docs/switch-daylight.png" alt="DAYLIGHT theme"></td>
  </tr>
</table>

## Requirements

- Windows 10 or 11, 64-bit. The fast Bluetooth connection mode needs Windows 11 22H2 or later.
- A Bluetooth adapter with Bluetooth Low Energy (most built-in adapters do).
- **[ViGEmBus](https://github.com/nefarius/ViGEmBus/releases/latest)** by Nefarius, the virtual controller driver. **Required.**
- **[HidHide](https://github.com/nefarius/HidHide/releases/latest)** by Nefarius. Optional, to hide the real controller from games.

## Install

1. Install **[ViGEmBus](https://github.com/nefarius/ViGEmBus/releases/latest)** and restart if asked.
2. Download `PixelNeonSwitchPro2-Setup-1.1.0.exe` from the **[latest release](https://github.com/Pixel-Neon-Lab/pixel-neon-switch-pro-2/releases/latest)** and run it.
3. Open Pixel Neon Switch Pro 2, then hold the small **sync button** on top of the controller until its lights run.
   The app pairs it and remembers it. Next time, any button wakes it up and it reconnects on its own.

Your settings and profiles live in `%APPDATA%\Pixel Neon Switch Pro 2\`. Uninstalling the app keeps them.

## Build from source

You need [Rust](https://rustup.rs) (stable, MSVC toolchain) and the Visual Studio Build Tools.

```
cd app
cargo build --release
```

The app is `app\target\release\pixel-neon-switch-pro-2.exe`.
The installer is built with [Inno Setup 6](https://jrsoftware.org/isinfo.php), from the repository root:

```
ISCC.exe installer\PixelNeonSwitchPro2.iss
```

Handy for testing without a controller: `--screenshot <file.png>` draws the window and saves it,
and the environment variable `PNSP2_DEMO=1` fills in a sample player.

## License

Pixel Neon Switch Pro 2 is free software under the [GNU General Public License v3.0](LICENSE).
Third-party components and their licenses are listed in [THIRD-PARTY-NOTICES.md](THIRD-PARTY-NOTICES.md).

Pixel Neon Switch Pro 2 is an independent project. It is not affiliated with, endorsed or sponsored by Nintendo.
Nintendo Switch and Joy-Con are trademarks of Nintendo. Xbox is a trademark of Microsoft, PlayStation and DualShock are trademarks of Sony Interactive Entertainment.

## More from the lab

**[pixelneonlab.com](https://pixelneonlab.com)**

<p align="center">Made with love by Mel & Ada</p>
