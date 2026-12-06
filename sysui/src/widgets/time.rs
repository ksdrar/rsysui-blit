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
use chrono::Timelike;

use crate::{
    settings::{BatterySettings, SETTINGS},
    state::{BatteryState, STATE},
};

type Context = blit_desktop::DesktopContext<Backend>;

pub struct TimeWidget {}

impl Widget<Context> for &mut TimeWidget {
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
            Text::new(&state.time)
                .style(TextStyle::new().color(SETTINGS.colors.on_primary_container))
                .options(TextOptions::new().vertical_align(blit_gui::text::VerticalAlign::Center)),
        );
    }
}

pub fn run_background_thread(proxy: blit_desktop::EventLoopProxy<()>) {
    std::thread::Builder::new()
        .name("time".to_string())
        .spawn(move || {
            let delay = std::time::Duration::from_secs(1);

            let mut previous_hour: u32 = 0;
            let mut previous_minute: u32 = 0;

            loop {
                let local = chrono::Local::now();
                let hour = local.hour();
                let minute = local.minute();

                if hour == previous_hour && minute == previous_minute {
                    std::thread::sleep(delay);
                    continue;
                }

                let label = format!("{:0>2}:{:0>2}", hour, minute);

                {
                    let mut state = STATE.lock().unwrap();

                    state.time = label;
                }

                _ = proxy.send_event(());

                previous_hour = hour;
                previous_minute = minute;

                std::thread::sleep(delay);
            }
        })
        .unwrap();
}
