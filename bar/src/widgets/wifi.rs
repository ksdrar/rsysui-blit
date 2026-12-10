use blit::Ui;

use crate::state::{STATE, WifiState};

use super::status_icon;

type Context = blit_desktop::DesktopContext<blit_desktop::wgpu::Backend>;

pub fn build_widget(ui: Ui<'_, Context>, state: &WifiState) {
    status_icon(ui, state.label, state.active);
}

#[derive(Clone, Copy, PartialEq)]
enum WifiStatus {
    NoDevice,
    Disconnected,
    Connected(u8),
}

pub fn run_background_thread() {
    std::thread::Builder::new()
        .name("wifi".to_string())
        .spawn(move || {
            let delay = std::time::Duration::from_secs(1);

            let mut previous: Option<WifiStatus> = None;

            loop {
                let result = read_status();

                if previous != Some(result) {
                    let (label, active) = match result {
                        WifiStatus::NoDevice => ("󰤫", false),
                        WifiStatus::Disconnected => ("󰤮", false),
                        WifiStatus::Connected(strength) => {
                            let icons = ["󰤯", "󰤟", "󰤢", "󰤥", "󰤨"];

                            (icons[strength as usize], true)
                        }
                    };

                    {
                        let mut state = STATE.lock().unwrap();

                        state.wifi = WifiState { label, active };
                    }

                    previous = Some(result);

                    crate::refresh::broadcast();
                }

                std::thread::sleep(delay);
            }
        })
        .unwrap();
}

fn read_status() -> WifiStatus {
    let Some((iface, level)) = wireless_link() else {
        return WifiStatus::NoDevice;
    };

    let Ok(operstate) = std::fs::read_to_string(format!("/sys/class/net/{iface}/operstate")) else {
        return WifiStatus::NoDevice;
    };

    if operstate.trim() != "up" {
        return WifiStatus::Disconnected;
    }

    let strength = match level {
        _ if level >= -59. => 4,
        _ if level >= -69. => 3,
        _ if level >= -79. => 2,
        _ if level >= -89. => 1,
        _ => 0,
    };

    WifiStatus::Connected(strength)
}

/// the first wireless interface and its signal level in dBm, from /proc/net/wireless
fn wireless_link() -> Option<(String, f32)> {
    let wireless = std::fs::read_to_string("/proc/net/wireless").ok()?;

    wireless.lines().skip(2).find_map(|line| {
        let (iface, stats) = line.split_once(':')?;
        let level = stats
            .split_whitespace()
            .nth(2)?
            .trim_end_matches('.')
            .parse()
            .ok()?;

        Some((iface.trim().to_string(), level))
    })
}
