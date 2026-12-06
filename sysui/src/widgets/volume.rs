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
    state::{STATE, VolumeState},
};

type Context = blit_desktop::DesktopContext<Backend>;

pub struct VolumeWidget {}

impl Widget<Context> for &mut VolumeWidget {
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
                    Text::new(&state.volume.label)
                        .style(TextStyle::new().color(if state.volume.muted {
                            Color::rgba(
                                SETTINGS.colors.on_primary_container.red,
                                SETTINGS.colors.on_primary_container.green,
                                SETTINGS.colors.on_primary_container.blue,
                                97,
                            )
                        } else {
                            SETTINGS.colors.on_primary_container
                        }))
                        .options(
                            TextOptions::new()
                                .horizontal_align(blit_gui::text::HorizontalAlign::Center),
                        ),
                );
            });
    }
}

pub fn run_background_thread(proxy: blit_desktop::EventLoopProxy<()>) {
    std::thread::Builder::new()
        .name("volume".to_string())
        .spawn(move || {
            let mut command = cmd!("wpctl", "get-volume", "@DEFAULT_AUDIO_SINK@");

            let mut previous = None;
            let delay = std::time::Duration::from_millis(250);

            loop {
                let result: Option<(u8, bool)> = {
                    if let Ok(output) = command.output() {
                        let stdout = std::str::from_utf8(&output.stdout).unwrap();

                        let mut split = stdout.split_whitespace();

                        if let Some(Ok(volume)) = split
                            .nth(1)
                            .map(|it| it.parse::<f32>().map(|it| it * 100f32))
                        {
                            let muted = split.next();

                            Some((volume.floor() as u8, muted == Some("[MUTED]")))
                        } else {
                            None
                        }
                    } else {
                        None
                    }
                };

                if result != previous {
                    let mut muted = false;

                    let label = match &result {
                        Some((volume, m)) => {
                            if *m {
                                muted = true;
                                "󰝟"
                            } else if *volume < 33 {
                                "󰕿"
                            } else if *volume < 66 {
                                "󰖀"
                            } else {
                                "󰕾"
                            }
                        }
                        None => {
                            muted = true;
                            "󰝟"
                        }
                    };
                    {
                        let mut state = STATE.lock().unwrap();

                        state.volume = VolumeState { label, muted };
                    }

                    previous = result;

                    _ = proxy.send_event(());
                }

                std::thread::sleep(delay);
            }
        })
        .unwrap();
}
