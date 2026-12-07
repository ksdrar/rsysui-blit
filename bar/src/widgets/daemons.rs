use std::{
    collections::HashMap,
    process::{Child, Stdio},
    sync::{Arc, LazyLock, Mutex},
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
    settings::{DaemonSettings, SETTINGS},
    state::{DaemonState, STATE},
};

type Context = blit_desktop::DesktopContext<blit_desktop::wgpu::Backend>;

static CHILD_MAP: LazyLock<Arc<Mutex<HashMap<String, Child>>>> =
    LazyLock::new(|| Arc::new(Mutex::new(HashMap::new())));

pub fn build_widget(
    daemons: &[DaemonSettings],
    states: &[DaemonState],
) -> impl Widget<Context, Response = ()> {
    move |ui: Ui<'_, Context>| {
        let mut row = ui.layout(flex::row().gap(8.));

        for (index, daemon) in daemons.iter().enumerate() {
            let running = states.get(index).is_some_and(|state| state.running);

            row.child().build(|ui: Ui<'_, Context>| {
                build_daemon(ui, daemon, running);
            });
        }
    }
}

fn build_daemon(ui: Ui<'_, Context>, daemon: &DaemonSettings, running: bool) {
    let bright = running != daemon.flip_colors;

    let label = if running {
        &daemon.running_icon
    } else {
        &daemon.stopped_icon
    };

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
        Text::new(label)
            .style(TextStyle::new().color(if bright {
                SETTINGS.colors.on_primary_container
            } else {
                SETTINGS.colors.on_primary_container.with_alpha(97)
            }))
            .options(TextOptions::new().vertical_align(blit_gui::text::VerticalAlign::Center)),
    );

    if press.clicked {
        toggle(&daemon.cmd);
    }
}

fn toggle(command: &str) {
    let Ok(mut children) = CHILD_MAP.lock() else {
        return;
    };

    let alive = children
        .get_mut(command)
        .is_some_and(|child| matches!(child.try_wait(), Ok(None)));

    if children.contains_key(command) {
        if alive {
            if let Some(mut child) = children.remove(command) {
                let _ = child.kill();
                let _ = child.wait();
            }
        } else {
            children.remove(command);
        }
    } else if let Some(child) = spawn(command) {
        children.insert(command.to_string(), child);
    }
}

fn spawn(command: &str) -> Option<Child> {
    cmd!("/usr/bin/sh", "-c", command)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .ok()
}

pub fn run_background_thread(
    proxy: blit_desktop::EventLoopProxy<()>,
    daemons: &'static [DaemonSettings],
) {
    {
        let mut children = CHILD_MAP.lock().unwrap();

        for daemon in daemons {
            if !children.contains_key(&daemon.cmd)
                && let Some(child) = spawn(&daemon.cmd)
            {
                children.insert(daemon.cmd.clone(), child);
            }
        }
    }

    std::thread::Builder::new()
        .name("daemons".to_string())
        .spawn(move || {
            let delay = Duration::from_millis(250);

            loop {
                let running: Vec<bool> = {
                    let mut children = CHILD_MAP.lock().unwrap();

                    let mut running = Vec::with_capacity(daemons.len());
                    let mut exited = Vec::new();

                    for daemon in daemons {
                        match children.get_mut(&daemon.cmd) {
                            Some(child) => match child.try_wait() {
                                Ok(None) => running.push(true),
                                _ => {
                                    running.push(false);
                                    exited.push(daemon.cmd.clone());
                                }
                            },
                            None => running.push(false),
                        }
                    }

                    for command in exited {
                        children.remove(&command);
                    }

                    running
                };

                let changed = {
                    let state = STATE.lock().unwrap();

                    state.daemons.len() != running.len()
                        || state
                            .daemons
                            .iter()
                            .zip(&running)
                            .any(|(state, running)| state.running != *running)
                };

                if changed {
                    {
                        let mut state = STATE.lock().unwrap();

                        state.daemons = running
                            .iter()
                            .map(|running| DaemonState { running: *running })
                            .collect();
                    }

                    _ = proxy.send_event(());
                }

                std::thread::sleep(delay);
            }
        })
        .unwrap();
}
