use common::settings::Colors;
use saphyr::Yaml;

use crate::plugins::ExecuteResult;

nestify::nest! {
    #[derive(Debug)]*
    pub struct Settings {
        pub colors: Colors,
        pub icon_theme: String,
        pub launcher: pub struct Launcher {
            pub shell: pub struct Shell {
                pub history_path: String
            },
            pub applications: pub struct Applications {
                pub cache_path: String
            },
            pub custom_commands: Vec<pub struct CustomCommandsGroup {
                pub name: String,
                pub prefix: Option<String>,
                pub start_index: usize,
                pub execute_action: ExecuteResult,
                pub commands: Vec<pub struct CustomCommand {
                    pub name: String,
                    pub icon: Option<String>,
                    pub char_icon: Option<String>,
                    pub exec: String,
                }>
            }>
        }
    }
}

pub static SETTINGS: std::sync::LazyLock<Settings> = std::sync::LazyLock::new(init_settings);

fn home() -> String {
    std::env::var("HOME").unwrap_or_default()
}

fn init_settings() -> Settings {
    let mut s = Settings {
        colors: Colors::default(),
        icon_theme: "hicolor".into(),
        launcher: Launcher {
            shell: Shell {
                history_path: format!("{}/.local/state/ksdrar.launcher/shell.history", home()),
            },
            applications: Applications {
                cache_path: format!("{}/.cache/ksdrar.launcher.applications", home()),
            },
            custom_commands: Vec::new(),
        },
    };

    let Some(doc) = common::settings::get_doc() else {
        return s;
    };

    common::settings::get_colors(&doc, &mut s.colors);

    let Some(launcher) = doc.as_mapping_get("launcher") else {
        return s;
    };

    if let Some(icon_theme) = launcher.as_mapping_get("icon_theme").and_then(Yaml::as_str) {
        s.icon_theme = icon_theme.into();
    }

    if let Some(path) = launcher
        .as_mapping_get("shell")
        .and_then(|it| it.as_mapping_get("history_path"))
        .and_then(Yaml::as_str)
    {
        s.launcher.shell.history_path = path.into();
    }

    if let Some(path) = launcher
        .as_mapping_get("applications")
        .and_then(|it| it.as_mapping_get("cache_path"))
        .and_then(Yaml::as_str)
    {
        s.launcher.applications.cache_path = path.into();
    }

    if let Some(groups) = launcher
        .as_mapping_get("custom_commands")
        .and_then(Yaml::as_vec)
    {
        let mut start_index = 0;

        for group in groups {
            let Some(name) = group
                .as_mapping_get("name")
                .and_then(Yaml::as_str)
                .map(str::trim)
            else {
                continue;
            };

            let prefix = group
                .as_mapping_get("prefix")
                .and_then(Yaml::as_str)
                .map(str::trim);

            if prefix.is_some_and(|it| !it.starts_with(':')) {
                continue;
            }

            let sort = group
                .as_mapping_get("sort")
                .and_then(Yaml::as_bool)
                .unwrap_or(false);

            let execute_action = group
                .as_mapping_get("execute_action")
                .and_then(Yaml::as_str)
                .map(|it| match it {
                    "exit" => ExecuteResult::Exit,
                    "none" => ExecuteResult::None,
                    "refresh" => ExecuteResult::Refresh,
                    _ => ExecuteResult::Exit,
                })
                .unwrap_or(ExecuteResult::Exit);

            let mut commands = Vec::new();

            if let Some(entries) = group.as_mapping_get("entries").and_then(Yaml::as_vec) {
                for entry in entries {
                    let Some(name) = entry.as_mapping_get("name").and_then(Yaml::as_str) else {
                        continue;
                    };

                    let Some(exec) = entry.as_mapping_get("exec").and_then(Yaml::as_str) else {
                        continue;
                    };

                    commands.push(CustomCommand {
                        icon: entry
                            .as_mapping_get("icon")
                            .and_then(Yaml::as_str)
                            .map(String::from),
                        char_icon: entry
                            .as_mapping_get("char_icon")
                            .and_then(Yaml::as_str)
                            .map(String::from),
                        name: name.into(),
                        exec: exec.into(),
                    });
                }

                if sort {
                    commands.sort_by(|a, b| a.name.cmp(&b.name));
                }

                let commands_len = commands.len();

                s.launcher.custom_commands.push(CustomCommandsGroup {
                    name: name.into(),
                    prefix: prefix.map(String::from),
                    start_index,
                    commands,
                    execute_action,
                });

                start_index += commands_len;
            }
        }
    }

    s
}
