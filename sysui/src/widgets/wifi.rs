use blit::{
    Point, Ui, Widget,
    state::{self},
};
use blit_desktop::wgpu::Backend;
use blit_gui::{
    color::Color,
    rectangle::Rectangle,
    style::Fill,
    text::{Text, TextOptions, TextOverflow, TextStyle},
};
use blit_widget::layout::flex;

use crate::{
    cmd,
    settings::SETTINGS,
    state::{BluetoothState, STATE, WifiState},
    widgets,
};

type Context = blit_desktop::DesktopContext<Backend>;

pub struct WifiWidget {}

impl Widget<Context> for &mut WifiWidget {
    type Response = ();

    fn build(self, ui: Ui<'_, Context, state::Build>) -> Self::Response {
        let state = STATE.lock().unwrap();

        let mut container = ui.layout(
            flex::row()
                .align(blit_widget::layout::Align::Center)
                .justify(blit_widget::layout::Justify::Center),
        );

        container.insert(Rectangle::new().background(Fill::Solid(Color::TRANSPARENT)));

        container
            .child()
            .item(flex::item().width(32.).height(32.))
            .build(|ui: Ui<'_, blit_desktop::DesktopContext<Backend>>| {
                let mut container = ui.layout(
                    flex::row()
                        .align(blit_widget::layout::Align::Center)
                        .justify(blit_widget::layout::Justify::Center),
                );

                container.insert(Rectangle::new().background(Fill::Solid(Color::TRANSPARENT)));

                container.child().item(flex::item().width(32.)).insert(
                    Text::new(&state.wifi.label)
                        .style(TextStyle::new().color(if state.wifi.active {
                            SETTINGS.colors.on_primary_container
                        } else {
                            Color::rgba(
                                SETTINGS.colors.on_primary_container.red,
                                SETTINGS.colors.on_primary_container.green,
                                SETTINGS.colors.on_primary_container.blue,
                                97,
                            )
                        }))
                        .options(
                            TextOptions::new()
                                .horizontal_align(blit_gui::text::HorizontalAlign::Center),
                        ),
                );
            });
    }
}

#[derive(PartialEq)]
enum WifiStatus {
    Else(String),
    Connected((String, u8)),
}

pub fn run_background_thread(proxy: blit_desktop::EventLoopProxy<()>) {
    std::thread::Builder::new()
        .name("wifi".to_string())
        .spawn(move || {
            let interface_name = cmd!("iw", "dev").output().ok().and_then(|it| {
                let output = std::str::from_utf8(&it.stdout).unwrap();

                output
                    .lines()
                    .find_map(|it| it.trim().strip_prefix("Interface ").map(String::from))
            });

            let delay = std::time::Duration::from_secs(1);

            let mut previous: Option<WifiStatus> = None;

            loop {
                let result: WifiStatus = 'blk: {
                    let Some(iface) = interface_name.as_ref() else {
                        break 'blk WifiStatus::Else("No Wi-Fi device found".to_string());
                    };

                    let Ok(output) = cmd!("iw", iface, "link").output() else {
                        break 'blk WifiStatus::Else(format!("Device '{}' not available", iface));
                    };

                    let output = std::str::from_utf8(&output.stdout).unwrap();

                    if !output.trim_start().starts_with("Connected to") {
                        break 'blk WifiStatus::Else("Disconnected".to_string());
                    }

                    let Some(ssid) = output
                        .lines()
                        .find_map(|it| it.trim().strip_prefix("SSID: "))
                    else {
                        break 'blk WifiStatus::Else("Connected (No SSID)".to_string());
                    };

                    let Some(strength_dbm) = output.lines().find_map(|it| {
                        it.trim()
                            .strip_prefix("signal: ")
                            .and_then(|it| it[..it.len() - 4].parse::<i32>().ok())
                    }) else {
                        break 'blk WifiStatus::Connected((ssid.to_string(), 0));
                    };

                    let strength_level = match strength_dbm {
                        _ if strength_dbm >= -59 => 4,
                        _ if strength_dbm >= -69 => 3,
                        _ if strength_dbm >= -79 => 2,
                        _ if strength_dbm >= -89 => 1,
                        _ => 0,
                    };

                    break 'blk WifiStatus::Connected((ssid.to_string(), strength_level));
                };

                let result = Some(result);

                if result != previous {
                    let label = match &result {
                        Some(WifiStatus::Else(s)) => {
                            if s.to_lowercase() == "disconnected" {
                                "󰤮"
                            } else {
                                "󰤫"
                            }
                        }
                        Some(WifiStatus::Connected((_, strength))) => {
                            let icons = ["󰤯", "󰤟", "󰤢", "󰤥", "󰤨"];

                            icons[*strength as usize]
                        }
                        _ => unreachable!(),
                    };

                    {
                        let mut state = STATE.lock().unwrap();

                        state.wifi = WifiState {
                            label,
                            active: !matches!(result, Some(WifiStatus::Else(_))),
                        };
                    }

                    previous = result;

                    _ = proxy.send_event(());
                }

                std::thread::sleep(delay);
            }
        })
        .unwrap();
}
