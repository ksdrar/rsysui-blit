use std::process::Stdio;

use crate::cmd;

/// volume (0.0 to 1.0) and mute state of a PipeWire target, as reported by `wpctl get-volume`
pub fn get_volume(target: &str) -> Option<(f32, bool)> {
    let output = cmd!("wpctl", "get-volume", target)
        .stderr(Stdio::null())
        .output()
        .ok()?;

    let stdout = String::from_utf8_lossy(&output.stdout);
    let mut split = stdout.split_whitespace();

    let volume = split.nth(1)?.parse().ok()?;

    Some((volume, split.next() == Some("[MUTED]")))
}

pub fn volume_icon(volume: f32, muted: bool) -> &'static str {
    let percent = (volume * 100.0).round() as u32;

    if muted {
        "󰝟"
    } else if percent < 33 {
        "󰕿"
    } else if percent < 66 {
        "󰖀"
    } else {
        "󰕾"
    }
}

/// runs `wpctl` with the given arguments and discards its output
pub fn wpctl(args: &[&str]) {
    _ = cmd!("wpctl")
        .args(args)
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status();
}
