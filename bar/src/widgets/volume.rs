use std::{
    process::Stdio,
    sync::{OnceLock, mpsc},
};

use blit::{Axis, Ui, Widget};
use blit_desktop::wgpu::Backend;
use blit_gui::{
    color::Color,
    rectangle::Rectangle,
    style::Fill,
    text::{Text, TextOptions, TextStyle},
};
use blit_widget::{interact, layout::flex};
use common::cmd;

use crate::{
    settings::SETTINGS,
    state::{STATE, VolumeState},
};

type Context = blit_desktop::DesktopContext<blit_desktop::wgpu::Backend>;

#[derive(Clone, Copy)]
enum VolumeAction {
    Up,
    Down,
    ToggleMute,
}

static ACTIONS: OnceLock<mpsc::Sender<VolumeAction>> = OnceLock::new();

fn send_action(action: VolumeAction) {
    if let Some(sender) = ACTIONS.get() {
        _ = sender.send(action);
    }
}

fn dispatch(action: VolumeAction) {
    let member = match action {
        VolumeAction::Up => "Up",
        VolumeAction::Down => "Down",
        VolumeAction::ToggleMute => "ToggleMute",
    };

    _ = cmd!(
        "busctl",
        "--user",
        "call",
        "ksdrar.sysui.dbus",
        "/ksdrar/dbus/Volume",
        "ksdrar.Volume",
        member
    )
    .stdout(Stdio::null())
    .stderr(Stdio::null())
    .status();
}

pub fn build_widget(state: &VolumeState) -> impl Widget<Context, Response = ()> {
    move |ui: Ui<'_, Context>| {
        let mut container = ui.layout(
            flex::row()
                .align(blit_widget::layout::Align::Center)
                .justify(blit_widget::layout::Justify::Center),
        );

        let press = container.interact(interact::press());
        let scroll = container.interact(interact::scroll().axis(Axis::Vertical));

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
                        .style(TextStyle::new().color(if state.muted {
                            SETTINGS.colors.on_primary_container.with_alpha(97)
                        } else {
                            SETTINGS.colors.on_primary_container
                        }))
                        .options(
                            TextOptions::new()
                                .horizontal_align(blit_gui::text::HorizontalAlign::Center),
                        ),
                );
            });

        if press.clicked {
            send_action(VolumeAction::ToggleMute);
        }

        let scrollable = SETTINGS
            .volume
            .as_ref()
            .is_some_and(|volume| volume.scrollable);

        if scrollable && !scroll.continuous && scroll.delta.y != 0.0 {
            send_action(if scroll.delta.y < 0.0 {
                VolumeAction::Up
            } else {
                VolumeAction::Down
            });
        }
    }
}

pub fn run_background_thread() {
    let (actions_tx, actions) = mpsc::channel();

    if ACTIONS.set(actions_tx).is_err() {
        return;
    }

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

                    crate::refresh::broadcast();
                }

                match actions.recv_timeout(delay) {
                    Ok(action) => {
                        dispatch(action);

                        while let Ok(action) = actions.try_recv() {
                            dispatch(action);
                        }
                    }
                    Err(mpsc::RecvTimeoutError::Timeout) => {}
                    Err(mpsc::RecvTimeoutError::Disconnected) => break,
                }
            }
        })
        .unwrap();
}
