use blit::{
    Ui, Widget,
    state::{self},
};
use blit_desktop::wgpu::Backend;
use blit_gui::{
    color::Color,
    rectangle::Rectangle,
    style::Fill,
    text::{Text, TextOptions, TextStyle},
};
use blit_widget::layout::flex;

use crate::{
    cmd,
    settings::SETTINGS,
    state::{BluetoothState, STATE},
};

type Context = blit_desktop::DesktopContext<Backend>;

pub struct BluetoothWidget {}

impl Widget<Context> for &mut BluetoothWidget {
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
                    Text::new(&state.bluetooth.label)
                        .style(TextStyle::new().color(if state.bluetooth.active {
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
            let powered_regexp = regex::Regex::new(r".+Powered: (\w+)").unwrap();
            let discovering_regexp = regex::Regex::new(r".+Discovering: (\w+)").unwrap();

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

                    if powered_regexp
                        .captures(controller_info)
                        .and_then(|it| it.get(1))
                        .map(|it| it.as_str() == "yes")
                        != Some(true)
                    {
                        break 'blk BluetoothStatus::Off;
                    };

                    let Ok(connected_devices) = connected_devices_cmd.output() else {
                        break 'blk BluetoothStatus::Idle;
                    };

                    let connected_devices = std::str::from_utf8(&connected_devices.stdout).unwrap();

                    if connected_devices.trim().is_empty() {
                        if discovering_regexp
                            .captures(controller_info)
                            .and_then(|it| it.get(1))
                            .map(|it| it.as_str() == "yes")
                            == Some(true)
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
