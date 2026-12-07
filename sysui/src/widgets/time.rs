use blit::{Sides, Ui, Widget};
use blit_gui::{
    rectangle::Rectangle,
    style::{BorderRadius, Fill},
    text::{Text, TextOptions, TextStyle},
};
use blit_widget::layout::flex;
use chrono::Timelike;

use crate::{settings::SETTINGS, state::STATE};

type Context = blit_desktop::DesktopContext<blit_desktop::wgpu::Backend>;

pub fn build_widget(state: &str) -> impl Widget<Context, Response = ()> {
    move |ui: Ui<'_, Context>| {
        let mut container = ui
            .layout(
                flex::row()
                    .align(blit_widget::layout::Align::Center)
                    .justify(blit_widget::layout::Justify::Center),
            )
            .pad(Sides::x(16.));

        container.insert(
            Rectangle::new()
                .background(Fill::Solid(SETTINGS.colors.primary_container))
                .radius(BorderRadius::all(16.)),
        );

        container.child().item(flex::item().height(32.)).insert(
            Text::new(&state)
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
