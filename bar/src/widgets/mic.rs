use std::{
    process::Stdio,
    sync::{OnceLock, mpsc},
    time::Duration,
};

use blit::{Sides, Ui, Widget};
use blit_gui::{
    rectangle::Rectangle,
    style::{BorderRadius, Fill},
    text::{Text, TextOptions, TextStyle},
};
use blit_widget::{interact, layout::flex};
use common::cmd;

use crate::{
    settings::SETTINGS,
    state::{MicState, STATE},
};

type Context = blit_desktop::DesktopContext<blit_desktop::wgpu::Backend>;

static TOGGLE: OnceLock<mpsc::Sender<()>> = OnceLock::new();

pub fn build_widget(state: &MicState) -> impl Widget<Context, Response = ()> {
    move |ui: Ui<'_, Context>| {
        let alert = SETTINGS.mic.as_ref().is_some_and(|mic| mic.alert);

        let mut container = ui
            .layout(
                flex::row()
                    .align(blit_widget::layout::Align::Center)
                    .justify(blit_widget::layout::Justify::Center),
            )
            .pad(Sides::x(16.));

        let press = container.interact(interact::press());

        container.insert(
            Rectangle::new()
                .background(Fill::Solid(if state.muted && alert {
                    SETTINGS.colors.error_container
                } else {
                    SETTINGS.colors.primary_container
                }))
                .radius(BorderRadius::all(16.)),
        );

        container.child().item(flex::item().height(32.)).insert(
            Text::new(state.label)
                .style(TextStyle::new().color(if state.muted {
                    if alert {
                        SETTINGS.colors.on_error_container
                    } else {
                        SETTINGS.colors.on_primary_container.with_alpha(97)
                    }
                } else {
                    SETTINGS.colors.on_primary_container
                }))
                .options(TextOptions::new().vertical_align(blit_gui::text::VerticalAlign::Center)),
        );

        if press.clicked
            && let Some(toggle) = TOGGLE.get()
        {
            _ = toggle.send(());
        }
    }
}

fn toggle() {
    _ = cmd!("wpctl", "set-mute", "@DEFAULT_SOURCE@")
        .arg("toggle")
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status();
}

pub fn run_background_thread() {
    let (toggle_tx, toggles) = mpsc::channel();

    if TOGGLE.set(toggle_tx).is_err() {
        return;
    }

    std::thread::Builder::new()
        .name("mic".to_string())
        .spawn(move || {
            let mut command = cmd!("wpctl", "get-volume", "@DEFAULT_SOURCE@");

            let delay = Duration::from_millis(100);

            let mut previous: Option<bool> = None;

            loop {
                let muted = command
                    .output()
                    .ok()
                    .map(|output| String::from_utf8_lossy(&output.stdout).contains("[MUTED]"));

                if let Some(muted) = muted
                    && previous != Some(muted)
                {
                    {
                        let mut state = STATE.lock().unwrap();

                        state.mic = MicState {
                            label: if muted { "󰍭" } else { "󰍬" },
                            muted,
                        };
                    }

                    previous = Some(muted);

                    crate::refresh::broadcast();
                }

                match toggles.recv_timeout(delay) {
                    Ok(()) => {
                        toggle();

                        while toggles.try_recv().is_ok() {
                            toggle();
                        }
                    }
                    Err(mpsc::RecvTimeoutError::Timeout) => {}
                    Err(mpsc::RecvTimeoutError::Disconnected) => break,
                }
            }
        })
        .unwrap();
}
