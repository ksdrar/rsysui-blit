use std::{io::BufRead, process::Stdio};

use blit::{
    Corners, Sides, Ui, Widget,
    state::{self},
};
use blit_desktop::wgpu::Backend;
use blit_gui::{
    color::Color,
    rectangle::Rectangle,
    style::Fill,
    text::{Text, TextStyle},
};
use blit_widget::{
    interact,
    layout::{Align, Justify, flex},
};

use crate::{
    cmd,
    settings::SETTINGS,
    state::{STATE, Workspace, WorkspacesState},
};

type Context = blit_desktop::DesktopContext<Backend>;

pub struct WorkspacesWidget {}

impl Widget<Context> for &mut WorkspacesWidget {
    type Response = ();

    fn build(self, ui: Ui<'_, Context, state::Build>) -> Self::Response {
        let state = STATE.lock().unwrap();

        let mut workspaces = ui.layout(flex::row()).pad(Sides::x(8.));
        workspaces.insert(
            Rectangle::new()
                .background(SETTINGS.colors.primary_container)
                .radius(Corners::all(16.)),
        );

        workspaces.child().build(|mut ui: blit::Ui<'_, Context>| {
            let mut clicked = false;
            let items = ui.scope();

            for (index, workspace) in state.workspaces.workspaces.iter().enumerate() {
                let item = ui.resolve(items, index);
                let press = ui.node(item).interact(interact::press());
                if press.clicked {
                    clicked = true;

                    _ = cmd!(
                        "hyprctl",
                        "dispatch",
                        &format!("hl.dsp.focus({{ workspace = {} }})", workspace.id)
                    )
                    .stdout(Stdio::null())
                    .stderr(Stdio::null())
                    .spawn();
                }
            }

            let mut group = ui.layout(flex::row().align(blit_widget::layout::Align::Start));
            for (index, workspace) in state.workspaces.workspaces.iter().enumerate() {
                group
                    .child_in(items, index)
                    .item(flex::item().height(32.))
                    .build(|ui: blit::Ui<'_, Context>| {
                        let mut button =
                            ui.layout(flex::row().align(Align::Center).justify(Justify::Center));

                        button.child().build(
                            |ui: Ui<'_, blit_desktop::DesktopContext<Backend>>| {
                                let mut container = ui.layout(flex::row()).pad(4.);

                                container.insert(
                                    Rectangle::new().background(Fill::Solid(Color::TRANSPARENT)),
                                );

                                container
                                    .child()
                                    .item(flex::item().width(24.).height(24.))
                                    .build(|ui: Ui<'_, blit_desktop::DesktopContext<Backend>>| {
                                        let mut container = ui.layout(
                                            flex::row()
                                                .align(Align::Center)
                                                .justify(Justify::Center),
                                        );

                                        container.insert(
                                            Rectangle::new()
                                                .background(Fill::Solid(
                                                    if !workspace.urgent.is_empty() {
                                                        Color::from_hex_str("#f8b643").unwrap_or(
                                                            SETTINGS.colors.error_container,
                                                        )
                                                    } else if workspace.id
                                                        == state.workspaces.active
                                                    {
                                                        SETTINGS.colors.on_primary_container
                                                    } else {
                                                        Color::TRANSPARENT
                                                    },
                                                ))
                                                .radius(Corners::all(4.)),
                                        );

                                        container.child().item(flex::item()).insert(
                                            Text::new(&workspace.id.to_string()).style(
                                                TextStyle::new().color(
                                                    if !workspace.urgent.is_empty() {
                                                        Color::BLACK
                                                    } else if workspace.id
                                                        == state.workspaces.active
                                                    {
                                                        SETTINGS.colors.primary_container
                                                    } else {
                                                        SETTINGS.colors.on_primary_container
                                                    },
                                                ),
                                            ),
                                        );
                                    });
                            },
                        );
                    });
            }
            clicked
        });
    }
}

pub fn run_background_thread(proxy: blit_desktop::EventLoopProxy<()>) {
    std::thread::Builder::new()
        .name("workspaces".to_string())
        .spawn(move || {
            let mut workspace_command = cmd!("hyprctl", "workspaces", "-j");
            let mut clients_command = cmd!("hyprctl", "clients");

            let workspaces_regexp = regex::Regex::new(r#""id": (\d+),"#).unwrap();

            let mut workspaces: Vec<Workspace> = Vec::with_capacity(10);

            if let Ok(output) = workspace_command.output() {
                let output = std::str::from_utf8(&output.stdout).unwrap();

                for capture in workspaces_regexp.captures_iter(output) {
                    if let Some(Ok(id)) = capture.get(1).map(|it| it.as_str().parse::<u8>()) {
                        workspaces.push(Workspace {
                            id,
                            urgent: Vec::new(),
                        })
                    }
                }
            }

            let get_active_workspace = || match cmd!("hyprctl", "monitors").output() {
                Err(_) => 0,
                Ok(output) => {
                    let output = std::str::from_utf8(&output.stdout).unwrap();

                    let mut active_workspace: &str = "";

                    for line in output.lines() {
                        let line = line.trim();

                        if let Some(awl) = line.strip_prefix("active workspace: ") {
                            if let Some(aw) = awl.split(" ").next() {
                                active_workspace = aw;
                            }
                        } else if let Some(f) = line.strip_prefix("focused: ")
                            && f == "yes"
                        {
                            break;
                        }
                    }

                    active_workspace.parse::<u8>().unwrap_or_default()
                }
            };

            let mut active_workspace: u8 = get_active_workspace();

            workspaces.sort_unstable_by_key(|it| it.id);

            {
                let mut state = STATE.lock().unwrap();

                state.workspaces = WorkspacesState {
                    workspaces: workspaces.clone(),
                    active: active_workspace,
                };
            }

            _ = proxy.send_event(());

            loop {
                let stream = std::os::unix::net::UnixStream::connect(format!(
                    "{}/hypr/{}/.socket2.sock",
                    std::env::var("XDG_RUNTIME_DIR").unwrap(),
                    std::env::var("HYPRLAND_INSTANCE_SIGNATURE").unwrap()
                ))
                .expect("Could not connect to Hyprland socket");

                let reader = std::io::BufReader::new(stream);
                let mut lines = reader.lines();

                while let Some(Ok(line)) = lines.next() {
                    let mut send = false;
                    if let Some(fm) = line.strip_prefix("focusedmon>>") {
                        let mut split = fm.split(",");
                        if let Some(Ok(aw)) = split.nth(1).map(|it| it.parse::<u8>()) {
                            active_workspace = aw;
                            send = true;
                        }
                    } else if let Some(mw) = line.strip_prefix("moveworkspace>>") {
                        if let Some(Ok(c_aw)) = mw.split(",").next().map(|it| it.parse::<u8>()) {
                            active_workspace = c_aw;
                            send = true;
                        }
                    } else if let Some(_m) = line.strip_prefix("monitorremoved>>") {
                        active_workspace = get_active_workspace();
                        send = true;
                    } else if let Some(id) = line.strip_prefix("workspace>>") {
                        if let Ok(id) = id.parse::<u8>() {
                            active_workspace = id;
                            send = true;
                        }
                    } else if let Some(id) = line.strip_prefix("createworkspace>>") {
                        if let Ok(id) = id.parse::<u8>() {
                            active_workspace = id;
                            workspaces.push(Workspace {
                                id,
                                urgent: Vec::new(),
                            });

                            send = true;
                        }
                    } else if let Some(id) = line.strip_prefix("destroyworkspace>>") {
                        if let Ok(Some(index)) = id
                            .parse::<u8>()
                            .map(|id| workspaces.iter().position(|it| it.id == id))
                        {
                            workspaces.remove(index);

                            send = true;
                        }
                    } else if let Some(id) = line.strip_prefix("activewindowv2>>") {
                        if let Some(workspace) = workspaces
                            .iter_mut()
                            .find(|it| it.urgent.contains(&id.to_string()))
                            && let Some(index) = workspace.urgent.iter().position(|it| *it == id)
                        {
                            workspace.urgent.remove(index);

                            send = true;
                        }
                    } else if let Some(id) = line.strip_prefix("closewindow>>") {
                        if let Some(workspace) = workspaces
                            .iter_mut()
                            .find(|it| it.urgent.contains(&id.to_string()))
                            && let Some(index) = workspace.urgent.iter().position(|it| *it == id)
                        {
                            workspace.urgent.remove(index);

                            send = true;
                        }
                    } else if let Some(id) = line.strip_prefix("urgent>>")
                        && let Ok(output) = clients_command.output()
                    {
                        let output = std::str::from_utf8(&output.stdout).unwrap();

                        let mut lines = output.lines();

                        let mut workspace_id: Option<u8> = None;

                        'outside: while let Some(line) = lines.next() {
                            if line.starts_with(&format!("Window {id}")) {
                                for line in lines.by_ref() {
                                    let line = line.trim();

                                    if line.starts_with("workspace:") {
                                        if let Some(Ok(workspace)) =
                                            line.split(" ").nth(1).map(|it| it.parse::<u8>())
                                        {
                                            workspace_id = Some(workspace);
                                        }

                                        break 'outside;
                                    }
                                }
                            }
                        }

                        if let Some(workspace_id) = workspace_id
                            && workspace_id != active_workspace
                        {
                            if let Some(workspace) =
                                workspaces.iter_mut().find(|it| it.id == workspace_id)
                            {
                                workspace.urgent.push(id.to_string());
                            }

                            send = true;
                        }
                    }

                    if send {
                        workspaces.sort_unstable_by_key(|it| it.id);

                        {
                            let mut state = STATE.lock().unwrap();

                            state.workspaces = WorkspacesState {
                                workspaces: workspaces.clone(),
                                active: active_workspace,
                            };
                        }

                        _ = proxy.send_event(());
                    }
                }

                std::thread::sleep(std::time::Duration::from_secs(1));
            }
        })
        .unwrap();
}
