use std::{
    process::Stdio,
    sync::{LazyLock, Mutex},
    time::{Duration, Instant},
};

use common::cmd;
use smol::stream::StreamExt;

use crate::settings::SETTINGS;

static LAST_SHOWN: LazyLock<Mutex<Option<Instant>>> = LazyLock::new(|| Mutex::new(None));

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Indicator {
    Levels {
        icon: &'static str,
        percent: f32,
        muted: bool,
    },
    Caps(bool),
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Message {
    Hide,
    Show(Indicator),
}

pub fn run_background_thread(proxy: blit_desktop::EventLoopProxy<Message>) {
    std::thread::Builder::new()
        .name("indicators-dbus".to_string())
        .spawn({
            let proxy = proxy.clone();

            move || {
                smol::block_on(async {
                    if let Err(error) = run_dbus(proxy).await {
                        eprintln!("indicators dbus: {error}");
                    }
                });
            }
        })
        .unwrap();

    std::thread::Builder::new()
        .name("indicators-timeout".to_string())
        .spawn(move || {
            let delay = Duration::from_millis(100);
            let max_time = Duration::from_millis(2500);

            loop {
                {
                    let mut last = LAST_SHOWN.lock().unwrap();

                    // send while holding the lock so a new Show cannot be enqueued
                    // between clearing the deadline and the Hide reaching the loop
                    if last.is_some_and(|last| last.elapsed() > max_time) {
                        *last = None;

                        _ = proxy.send_event(Message::Hide);
                    }
                }

                std::thread::sleep(delay);
            }
        })
        .unwrap();
}

fn show(proxy: &blit_desktop::EventLoopProxy<Message>, indicator: Indicator) {
    let mut last = LAST_SHOWN.lock().unwrap();

    *last = Some(Instant::now());

    _ = proxy.send_event(Message::Show(indicator));
}

async fn run_dbus(proxy: blit_desktop::EventLoopProxy<Message>) -> zbus::Result<()> {
    let connection = zbus::Connection::session().await?;
    connection.request_name("ksdrar.sysui.dbus").await?;

    let brightness_levels = brightness_levels();

    let mut caps_lock = false;

    let mut stream = zbus::MessageStream::from(&connection);

    while let Some(message) = stream.next().await {
        let Ok(message) = message else {
            continue;
        };

        let header = message.header();

        if header.message_type() != zbus::message::Type::MethodCall {
            continue;
        }

        let (Some(path), Some(interface), Some(member)) =
            (header.path(), header.interface(), header.member())
        else {
            continue;
        };

        match (path.as_str(), interface.as_str(), member.as_str()) {
            ("/ksdrar/dbus/Caps", "ksdrar.Caps", "Toggle") => {
                caps_lock = !caps_lock;

                show(&proxy, Indicator::Caps(caps_lock));
            }
            ("/ksdrar/dbus/Volume", "ksdrar.Volume", action) => {
                let handled = match action {
                    "Up" => {
                        _ = cmd!(
                            "wpctl",
                            "set-volume",
                            "-l",
                            "1",
                            "@DEFAULT_AUDIO_SINK@",
                            "0.1+"
                        )
                        .stdout(Stdio::null())
                        .stderr(Stdio::null())
                        .status();

                        true
                    }
                    "Down" => {
                        _ = cmd!(
                            "wpctl",
                            "set-volume",
                            "-l",
                            "1",
                            "@DEFAULT_AUDIO_SINK@",
                            "0.1-"
                        )
                        .stdout(Stdio::null())
                        .stderr(Stdio::null())
                        .status();

                        true
                    }
                    "ToggleMute" => {
                        _ = cmd!("wpctl", "set-mute", "@DEFAULT_AUDIO_SINK@", "toggle")
                            .stdout(Stdio::null())
                            .stderr(Stdio::null())
                            .status();

                        true
                    }
                    _ => false,
                };

                if handled {
                    show_volume(&proxy);
                }
            }
            ("/ksdrar/dbus/Brightness", "ksdrar.Brightness", action) => {
                if let Some(percent) = brightness(action, &brightness_levels) {
                    show(
                        &proxy,
                        Indicator::Levels {
                            icon: brightness_icon(percent),
                            percent,
                            muted: false,
                        },
                    );
                }
            }
            _ => {}
        }

        _ = connection.reply(&header, &"").await;
    }

    Ok(())
}

fn brightness_levels() -> Vec<usize> {
    let Some(brightness) = SETTINGS.brightness.as_ref() else {
        return Vec::new();
    };

    if brightness.steps == 0 || brightness.max < brightness.min {
        return Vec::new();
    }

    let range = brightness.max - brightness.min;

    (0..=brightness.steps)
        .map(|i| brightness.min + range * i / brightness.steps)
        .collect()
}

fn show_volume(proxy: &blit_desktop::EventLoopProxy<Message>) {
    let Some((percent, muted)) = volume_state() else {
        return;
    };

    show(
        proxy,
        Indicator::Levels {
            icon: volume_icon(percent, muted),
            percent: percent as f32,
            muted,
        },
    );
}

fn volume_state() -> Option<(f64, bool)> {
    let output = cmd!("wpctl", "get-volume", "@DEFAULT_AUDIO_SINK@")
        .output()
        .ok()?;

    let output = String::from_utf8_lossy(&output.stdout);

    let mut split = output.split_whitespace();

    let percent = split.nth(1)?.parse::<f64>().ok()?;

    Some((percent, split.next() == Some("[MUTED]")))
}

fn volume_icon(percent: f64, muted: bool) -> &'static str {
    if muted {
        "󰝟"
    } else if percent < 0.33 {
        "󰕿"
    } else if percent < 0.66 {
        "󰖀"
    } else {
        "󰕾"
    }
}

fn brightness_icon(percent: f32) -> &'static str {
    match percent {
        p if p <= 0.14 => "󰃚",
        p if p <= 0.29 => "󰃛",
        p if p <= 0.44 => "󰃜",
        p if p <= 0.59 => "󰃝",
        p if p <= 0.74 => "󰃞",
        p if p <= 0.89 => "󰃟",
        _ => "󰃠",
    }
}

fn brightness(action: &str, levels: &[usize]) -> Option<f32> {
    let brightness_file = SETTINGS.brightness.as_ref().map(|it| &it.file_path)?;

    let current = std::fs::read_to_string(brightness_file).ok()?;
    let mut current: usize = current.trim().parse().ok()?;

    let current_index: usize = 'ci: {
        for i in 0..levels.len() {
            if levels[i] < current {
                if i + 1 >= levels.len() {
                    break 'ci i;
                }

                if current <= levels[i + 1] {
                    break 'ci i + 1;
                }
            }
        }

        0
    };

    let next = match action {
        "Up" if current_index + 1 < levels.len() => levels[current_index + 1],
        "Down" if current_index > 0 => levels[current_index - 1],
        _ => return None,
    };

    if next == current {
        return None;
    }

    current = next;

    _ = std::fs::write(brightness_file, current.to_string());

    Some(current as f32 / 100.)
}
