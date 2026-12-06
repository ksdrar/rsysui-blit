use blit::{
    Sides, Ui, Widget,
    state::{self},
};
use blit_desktop::wgpu::Backend;
use blit_gui::{
    color::Color,
    rectangle::Rectangle,
    style::{BorderRadius, Fill},
    text::{Text, TextOptions, TextStyle},
};
use blit_widget::layout::flex;

use crate::{
    settings::{BatterySettings, SETTINGS},
    state::{BatteryState, STATE},
};

type Context = blit_desktop::DesktopContext<Backend>;

pub struct BatteryWidget {}

impl Widget<Context> for &mut BatteryWidget {
    type Response = ();

    fn build(self, ui: Ui<'_, Context, state::Build>) -> Self::Response {
        let state = STATE.lock().unwrap();

        let mut container = ui
            .layout(
                flex::row()
                    .align(blit_widget::layout::Align::Center)
                    .justify(blit_widget::layout::Justify::Center),
            )
            .pad(Sides::x(16.));

        container.insert(
            Rectangle::new()
                .background(Fill::Solid(if state.battery.low {
                    SETTINGS.colors.error_container
                } else {
                    SETTINGS.colors.primary_container
                }))
                .radius(BorderRadius::all(16.)),
        );

        container.child().item(flex::item().height(32.)).insert(
            Text::new(&state.battery.label)
                .style(TextStyle::new().color(if state.battery.low {
                    SETTINGS.colors.on_error_container
                } else {
                    SETTINGS.colors.on_primary_container
                }))
                .options(TextOptions::new().vertical_align(blit_gui::text::VerticalAlign::Center)),
        );
    }
}

pub fn run_background_thread(
    proxy: blit_desktop::EventLoopProxy<()>,
    battery_settings: &'static BatterySettings,
) {
    std::thread::Builder::new()
        .name("battery".to_string())
        .spawn(move || {
            let mut previous_status = String::new();
            let mut previous_capacity = String::new();
            let mut previous_threshold = None;

            let delay = std::time::Duration::from_secs(1);

            loop {
                let status = std::fs::read_to_string(&battery_settings.status_path);
                let capacity = std::fs::read_to_string(&battery_settings.capacity_path);
                let threshold = if let Some(threshold_path) = &battery_settings.threshold_path {
                    std::fs::read_to_string(threshold_path).ok()
                } else {
                    None
                };

                if let (Ok(status), Ok(capacity)) = (status, capacity) {
                    if status == previous_status
                        && capacity == previous_capacity
                        && threshold == previous_threshold
                    {
                        std::thread::sleep(delay);

                        continue;
                    }

                    let threshold_set = threshold.as_ref().is_some_and(|it| it.trim() != "100");

                    let percentage = capacity.trim().parse::<u8>().unwrap_or_default();

                    let label = format!(
                        "{percentage}% {}{}",
                        match status.trim() {
                            "Charging" => "󱐋",
                            "Discharging" | "Full" => get_icon(percentage),
                            "Not charging" => "󰚥",
                            _ => "󱟩",
                        },
                        if threshold_set { "" } else { " 󰋔" }
                    );

                    {
                        let mut state = STATE.lock().unwrap();

                        state.battery = BatteryState {
                            label,
                            low: percentage <= 15 && status.trim() == "Discharging",
                        };
                    }

                    previous_status = status;
                    previous_capacity = capacity;
                    previous_threshold = threshold;

                    _ = proxy.send_event(());

                    std::thread::sleep(delay);
                }
            }
        })
        .unwrap();
}

fn get_icon(percentage: u8) -> &'static str {
    let icons = ["󱃍", "󰂎", "󰁺", "󰁻", "󰁼", "󰁽", "󰁾", "󰁿", "󰂀", "󰂁", "󰂂", "󰁹"];

    match percentage {
        0..=15 => icons[0],
        16..=23 => icons[1],
        24..=31 => icons[2],
        32..=39 => icons[3],
        40..=47 => icons[4],
        48..=55 => icons[5],
        56..=63 => icons[6],
        64..=71 => icons[7],
        72..=79 => icons[8],
        80..=87 => icons[9],
        88..=93 => icons[10],
        94.. => icons[11],
    }
}
