use std::{
    collections::HashMap,
    process::{Child, Stdio},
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
    settings::{DaemonSettings, SETTINGS},
    state::{DaemonState, STATE},
};

type Context = blit_desktop::DesktopContext<blit_desktop::wgpu::Backend>;

enum Command {
    Toggle(usize),
}

static TOGGLE: OnceLock<mpsc::Sender<Command>> = OnceLock::new();

pub fn build_widget(
    daemons: &[DaemonSettings],
    states: &[DaemonState],
) -> impl Widget<Context, Response = ()> {
    move |ui: Ui<'_, Context>| {
        let mut row = ui.layout(flex::row().gap(8.));

        for (index, daemon) in daemons.iter().enumerate() {
            let running = states.get(index).is_some_and(|state| state.running);

            row.child().build(|ui: Ui<'_, Context>| {
                build_daemon(ui, index, daemon, running);
            });
        }
    }
}

fn build_daemon(ui: Ui<'_, Context>, index: usize, daemon: &DaemonSettings, running: bool) {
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

    if press.clicked
        && let Some(toggle) = TOGGLE.get()
    {
        _ = toggle.send(Command::Toggle(index));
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

fn toggle(children: &mut HashMap<&'static str, Child>, command: &'static str) {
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
        children.insert(command, child);
    }
}

fn sync(children: &mut HashMap<&'static str, Child>, daemons: &'static [DaemonSettings]) {
    let mut running = Vec::with_capacity(daemons.len());
    let mut exited: Vec<&'static str> = Vec::new();

    for daemon in daemons {
        match children.get_mut(&daemon.cmd.as_ref()) {
            Some(child) => match child.try_wait() {
                Ok(None) => running.push(true),
                _ => {
                    running.push(false);
                    exited.push(daemon.cmd.as_ref());
                }
            },
            None => running.push(false),
        }
    }

    for command in exited {
        children.remove(&command.as_ref());
    }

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

        crate::refresh::broadcast();
    }
}

pub fn run_background_thread(daemons: &'static [DaemonSettings]) {
    let (toggle_tx, toggles) = mpsc::channel();

    if TOGGLE.set(toggle_tx).is_err() {
        return;
    }

    std::thread::Builder::new()
        .name("daemons".to_string())
        .spawn(move || {
            let mut children: HashMap<&'static str, Child> = HashMap::new();

            for daemon in daemons {
                if let Some(child) = spawn(&daemon.cmd) {
                    children.insert(&daemon.cmd, child);
                }
            }

            let delay = Duration::from_millis(250);

            loop {
                sync(&mut children, daemons);

                match toggles.recv_timeout(delay) {
                    Ok(Command::Toggle(index)) => {
                        if let Some(daemon) = daemons.get(index) {
                            toggle(&mut children, &daemon.cmd);
                        }

                        while let Ok(Command::Toggle(index)) = toggles.try_recv() {
                            if let Some(daemon) = daemons.get(index) {
                                toggle(&mut children, &daemon.cmd);
                            }
                        }
                    }
                    Err(mpsc::RecvTimeoutError::Timeout) => {}
                    Err(mpsc::RecvTimeoutError::Disconnected) => break,
                }
            }
        })
        .unwrap();
}
