//! Hiding the real controller from games with HidHide (Nefarius, installed separately):
//! this app registers itself so it still sees the controller,
//! hides the Nintendo devices only (our virtual Xbox / DualShock stay visible),
//! and turns the cloak on. Adapted from Steady Pad's hidhide.rs.

use std::path::PathBuf;
use std::process::Command;

fn cli() -> Option<PathBuf> {
    let base = std::env::var_os("ProgramFiles").map(PathBuf::from).unwrap_or_else(|| PathBuf::from(r"C:\Program Files"));
    let p = base.join(r"Nefarius Software Solutions\HidHide\x64\HidHideCLI.exe");
    p.exists().then_some(p)
}

pub fn installed() -> bool {
    cli().is_some()
}

fn run(args: &[&str]) -> Option<String> {
    let exe = cli()?;
    let mut c = Command::new(exe);
    c.args(args);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        c.creation_flags(0x0800_0000);
    }
    c.output().ok().map(|o| String::from_utf8_lossy(&o.stdout).to_string())
}

/// Hides (or shows again) the Nintendo devices. Returns what happened, in plain words.
pub fn set(hide: bool) -> String {
    if cli().is_none() {
        return "HidHide is not installed: games still see the real controller.".into();
    }
    if !hide {
        run(&["--cloak-off"]);
        return "The real controller is visible to games again.".into();
    }
    let me = std::env::current_exe().map(|p| p.display().to_string()).unwrap_or_default();
    run(&["--app-reg", &me]);
    let list = run(&["--dev-gaming"]).unwrap_or_default();
    let mut n = 0;
    for path in device_paths(&list) {
        if path.to_uppercase().contains("VID_057E") {
            run(&["--dev-hide", &path]);
            n += 1;
        }
    }
    run(&["--cloak-on"]);
    format!("{n} Nintendo device(s) hidden from games.")
}

/// The "deviceInstancePath" values of HidHideCLI's JSON list.
fn device_paths(json: &str) -> Vec<String> {
    let mut out = Vec::new();
    let key = "\"deviceInstancePath\"";
    let mut rest = json;
    while let Some(i) = rest.find(key) {
        rest = &rest[i + key.len()..];
        if let Some(a) = rest.find('"') {
            let after = &rest[a + 1..];
            if let Some(b) = after.find('"') {
                out.push(after[..b].replace("\\\\", "\\"));
                rest = &after[b + 1..];
                continue;
            }
        }
        break;
    }
    out
}

#[cfg(test)]
mod tests {
    #[test]
    fn reads_paths() {
        let j = r#"[{"devices":[{"present":true,"deviceInstancePath":"HID\\VID_057E&PID_2069\\7&1"}]}]"#;
        assert_eq!(super::device_paths(j), vec![r"HID\VID_057E&PID_2069\7&1".to_string()]);
    }
}
