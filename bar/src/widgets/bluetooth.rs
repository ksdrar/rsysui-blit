use blit::{Ui, Widget};
use blit_desktop::wgpu::Backend;
use blit_gui::{
    color::Color,
    rectangle::Rectangle,
    style::Fill,
    text::{Text, TextOptions, TextStyle},
};
use blit_widget::layout::flex;
use common::cmd;

use crate::{
    settings::SETTINGS,
    state::{BluetoothState, STATE},
};

type Context = blit_desktop::DesktopContext<blit_desktop::wgpu::Backend>;

pub fn build_widget(state: &BluetoothState) -> impl Widget<Context, Response = ()> {
    move |ui: Ui<'_, Context>| {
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
                    Text::new(&state.label)
                        .style(TextStyle::new().color(if state.active {
                            SETTINGS.colors.on_primary_container
                        } else {
                            SETTINGS.colors.on_primary_container.with_alpha(97)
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
enum BluetoothStatus {
    Off,
    Idle,
    Connected,
    Discovering,
}

pub fn run_background_thread(proxy: blit_desktop::EventLoopProxy<()>) {
    std::thread::Builder::new()
        .name("bluetooth".to_string())
        .spawn(move || {
            let mut controller_info_cmd = cmd!("bluetoothctl", "show");
            let mut connected_devices_cmd = cmd!("bluetoothctl", "devices", "Connected");

            let delay = std::time::Duration::from_secs(1);

            let mut previous: Option<BluetoothStatus> = None;

            loop {
                let result = 'blk: {
                    let Ok(controller_info) = controller_info_cmd.output() else {
                        break 'blk BluetoothStatus::Off;
                    };

                    let controller_info = std::str::from_utf8(&controller_info.stdout).unwrap();

                    if controller_info
                        .lines()
                        .map(|it| it.trim())
                        .find(|it| it.starts_with("Powered: "))
                        .and_then(|it| if &it[9..] == "yes" { Some(()) } else { None })
                        .is_none()
                    {
                        break 'blk BluetoothStatus::Off;
                    }

                    let Ok(connected_devices) = connected_devices_cmd.output() else {
                        break 'blk BluetoothStatus::Idle;
                    };

                    let connected_devices = std::str::from_utf8(&connected_devices.stdout).unwrap();

                    if connected_devices.trim().is_empty() {
                        if controller_info
                            .lines()
                            .map(|it| it.trim())
                            .find(|it| it.starts_with("Discovering: "))
                            .and_then(|it| if &it[13..] == "yes" { Some(()) } else { None })
                            .is_some()
                        {
                            break 'blk BluetoothStatus::Discovering;
                        } else {
                            break 'blk BluetoothStatus::Idle;
                        }
                    } else {
                        break 'blk BluetoothStatus::Connected;
                    }
                };

                let result = Some(result);

                if previous != result {
                    let label = match result.as_ref() {
                        Some(BluetoothStatus::Off) => "󰂲",
                        Some(BluetoothStatus::Idle) => "󰂯",
                        Some(BluetoothStatus::Connected) => "󰂱",
                        Some(BluetoothStatus::Discovering) => "󰂳",
                        _ => unreachable!(),
                    };

                    {
                        let mut state = STATE.lock().unwrap();

                        state.bluetooth = BluetoothState {
                            label,
                            active: result != Some(BluetoothStatus::Off),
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
