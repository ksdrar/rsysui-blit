use std::{
    path::Path,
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

use crate::{
    settings::SETTINGS,
    state::{CoolingState, STATE},
};

type Context = blit_desktop::DesktopContext<blit_desktop::wgpu::Backend>;

static TOGGLE: OnceLock<mpsc::Sender<()>> = OnceLock::new();

pub fn build_widget(state: &CoolingState) -> impl Widget<Context, Response = ()> {
    move |ui: Ui<'_, Context>| {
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
                .background(Fill::Solid(SETTINGS.colors.primary_container))
                .radius(BorderRadius::all(16.)),
        );

        container.child().item(flex::item().height(32.)).insert(
            Text::new(state.label)
                .style(TextStyle::new().color(if state.dim {
                    SETTINGS.colors.on_primary_container.with_alpha(97)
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

fn toggle(path: &Path) {
    if let Ok(state) = std::fs::read_to_string(path) {
        let new = match state.trim() {
            "2" => "0",
            _ => "2",
        };

        _ = std::fs::write(path, new);
    }
}

pub fn run_background_thread() {
    let (toggle_tx, toggles) = mpsc::channel();

    if TOGGLE.set(toggle_tx).is_err() {
        return;
    }

    std::thread::Builder::new()
        .name("cooling".to_string())
        .spawn(move || {
            let path = if let Some(cooling_settings) = SETTINGS.cooling.as_ref()
                && let Ok(dir) = Path::new(&cooling_settings.hwmon_path).read_dir()
                && let Some(hwmon_dir) = dir.flatten().find(|child| {
                    child.path().is_dir()
                        && child
                            .file_name()
                            .to_str()
                            .is_some_and(|name| name.starts_with("hwmon"))
                }) {
                hwmon_dir.path().join("pwm1_enable")
            } else {
                return;
            };

            let delay = Duration::from_millis(100);

            let mut previous = String::from("2");

            loop {
                if let Ok(state) = std::fs::read_to_string(&path) {
                    let new = state.trim();

                    if new != previous.as_str() {
                        let (label, dim) = match new {
                            "0" => ("MAX", false),
                            "2" => ("AUTO", true),
                            _ => ("UNKNOWN", true),
                        };

                        {
                            let mut state = STATE.lock().unwrap();

                            state.cooling = CoolingState { label, dim };
                        }

                        previous = new.to_string();

                        crate::refresh::broadcast();
                    }
                }

                match toggles.recv_timeout(delay) {
                    Ok(()) => {
                        toggle(&path);

                        while toggles.try_recv().is_ok() {
                            toggle(&path);
                        }
                    }
                    Err(mpsc::RecvTimeoutError::Timeout) => {}
                    Err(mpsc::RecvTimeoutError::Disconnected) => break,
                }
            }
        })
        .unwrap();
}
