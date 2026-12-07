use std::{
    path::{Path, PathBuf},
    sync::{
        LazyLock,
        atomic::{AtomicBool, Ordering},
    },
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

static WORKING_ATM: AtomicBool = AtomicBool::new(false);

static PWM_PATH: LazyLock<Option<PathBuf>> = LazyLock::new(|| {
    let hwmon_path = &SETTINGS.cooling.as_ref()?.hwmon_path;
    let dir = Path::new(hwmon_path).read_dir().ok()?;

    let hwmon = dir.flatten().find(|child| {
        child.path().is_dir()
            && child
                .file_name()
                .to_str()
                .is_some_and(|name| name.starts_with("hwmon"))
    })?;

    Some(hwmon.path().join("pwm1_enable"))
});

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

        if press.clicked {
            toggle();
        }
    }
}

fn toggle() {
    let Some(path) = PWM_PATH.as_ref() else {
        return;
    };

    if WORKING_ATM.swap(true, Ordering::Relaxed) {
        return;
    }

    if let Ok(state) = std::fs::read_to_string(path) {
        let new = match state.trim() {
            "2" => "0",
            _ => "2",
        };

        _ = std::fs::write(path, new);
    }

    WORKING_ATM.store(false, Ordering::Relaxed);
}

pub fn run_background_thread(proxy: blit_desktop::EventLoopProxy<()>) {
    let Some(path) = PWM_PATH.clone() else {
        return;
    };

    std::thread::Builder::new()
        .name("cooling".to_string())
        .spawn(move || {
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

                        _ = proxy.send_event(());
                    }
                }

                std::thread::sleep(delay);
            }
        })
        .unwrap();
}
