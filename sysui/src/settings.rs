use yaml_rust2::Yaml;

pub fn get_settings_doc() -> Option<Yaml> {
    std::fs::read_to_string(format!(
        "{}/.config/ksdrar.yaml",
        std::env::var("HOME").unwrap()
    ))
    .ok()
    .and_then(|it| yaml_rust2::YamlLoader::load_from_str(&it).ok())
    .and_then(|it| it.into_iter().next())
}

#[derive(Debug)]
pub struct Colors {
    pub accent: String,
    pub foreground: String,
    pub background: String,
    pub primary_container: String,
    pub on_primary_container: String,
    pub outline: String,
    pub error_container: String,
    pub on_error_container: String,
}

impl Default for Colors {
    fn default() -> Self {
        Self {
            accent: "blue".into(),
            foreground: "white".into(),
            background: "black".into(),
            primary_container: "black".into(),
            on_primary_container: "white".into(),
            outline: "gray".into(),
            error_container: "red".into(),
            on_error_container: "black".into(),
        }
    }
}

impl Colors {
    pub fn to_css(&self) -> String {
        format!(
            "
            :root {{
                --accent: {};
                --foreground: {};
                --background: {};
                --primary-container: {};
                --on-primary-container: {};
                --outline: {};
                --error-container: {};
                --on-error-container: {};
            }}
            ",
            self.accent,
            self.foreground,
            self.background,
            self.primary_container,
            self.on_primary_container,
            self.outline,
            self.error_container,
            self.on_error_container,
        )
    }
}

pub fn get_colors(doc: &yaml_rust2::Yaml, colors: &mut Colors) {
    if let Some(accent) = doc["colors"]["accent"].as_str() {
        colors.accent = accent.into();
    }
    if let Some(foreground) = doc["colors"]["foreground"].as_str() {
        colors.foreground = foreground.into();
    }
    if let Some(background) = doc["colors"]["background"].as_str() {
        colors.background = background.into();
    }
    if let Some(primary_container) = doc["colors"]["primary_container"].as_str() {
        colors.primary_container = primary_container.into();
    }
    if let Some(on_primary_container) = doc["colors"]["on_primary_container"].as_str() {
        colors.on_primary_container = on_primary_container.into();
    }
    if let Some(outline) = doc["colors"]["outline"].as_str() {
        colors.outline = outline.into();
    }
    if let Some(error_container) = doc["colors"]["error_container"].as_str() {
        colors.error_container = error_container.into();
    }
    if let Some(on_error_container) = doc["colors"]["on_error_container"].as_str() {
        colors.on_error_container = on_error_container.into();
    }
}

nestify::nest! {
    #[derive(Debug)]*
    pub struct Settings {
        pub colors: Colors,

        pub sysui: pub struct SysUI {
            pub brightness: Option<pub struct BrightnessSettings{
                pub min: usize,
                pub max: usize,
                pub steps: usize,
                pub file_path: String,

            }>,
            pub battery: Option<pub struct BatterySettings {
                pub status_path: String,
                pub capacity_path: String,
                pub threshold_path: Option<String>,

            }>,
            pub cooling: Option<pub struct CoolingSettings {
                pub hwmon_path: String,
            }>,
            pub volume: Option<pub struct VolumeSettings{
                pub scrollable: bool,
            }>,
            pub mic: Option<pub struct Mic {
                pub alert: bool,
            }>,
            pub daemons: Option<Vec<pub struct DaemonSettings {
                pub running_icon: String,
                pub stopped_icon: String,
                pub cmd: String,
                pub flip_colors: bool
            }>>,
        },
    }
}

pub static SETTINGS: std::sync::LazyLock<Settings> = std::sync::LazyLock::new(init_settings);

fn init_settings() -> Settings {
    let doc = get_settings_doc();

    let mut s = Settings {
        colors: Colors::default(),
        sysui: SysUI {
            brightness: None,
            battery: None,
            cooling: None,
            volume: None,
            mic: None,
            daemons: None,
        },
    };

    let Some(doc) = doc else {
        return s;
    };

    get_colors(&doc, &mut s.colors);

    let doc = &doc["sysui"];

    if let Some(brightness_file_path) = doc["brightness"]["file_path"].as_str()
        && std::fs::File::open(brightness_file_path).is_ok()
        && let Some(brightness_min) = doc["brightness"]["min"].as_i64()
        && let Some(brightness_max) = doc["brightness"]["max"].as_i64()
        && let Some(brightness_steps) = doc["brightness"]["steps"].as_i64()
        && brightness_min >= 0
        && brightness_max >= 0
        && brightness_steps >= 0
    {
        s.sysui.brightness = Some(BrightnessSettings {
            min: brightness_min as usize,
            max: brightness_max as usize,
            steps: brightness_steps as usize,
            file_path: brightness_file_path.into(),
        })
    }

    if let Some(battery_status_path) = doc["battery"]["status_path"].as_str()
        && std::fs::File::open(battery_status_path).is_ok()
        && let Some(battery_capacity_path) = doc["battery"]["capacity_path"].as_str()
        && std::fs::File::open(battery_capacity_path).is_ok()
    {
        s.sysui.battery = Some(BatterySettings {
            status_path: battery_status_path.into(),
            capacity_path: battery_capacity_path.into(),
            threshold_path: if let Some(battery_threshold_path) =
                doc["battery"]["threshold_path"].as_str()
                && std::fs::File::open(battery_threshold_path).is_ok()
            {
                Some(battery_threshold_path.into())
            } else {
                None
            },
        })
    }

    if let Some(cooling_hwmon_path) = doc["cooling"]["hwmon_path"].as_str()
        && std::fs::File::open(cooling_hwmon_path).is_ok()
    {
        s.sysui.cooling = Some(CoolingSettings {
            hwmon_path: cooling_hwmon_path.into(),
        })
    }

    if let Some(volume_scrollable) = doc["volume"]["scrollable"].as_bool() {
        s.sysui.volume = Some(VolumeSettings {
            scrollable: volume_scrollable,
        })
    }

    if let Some(mic_alert) = doc["mic"]["alert"].as_bool() {
        s.sysui.mic = Some(Mic { alert: mic_alert })
    }

    if let Some(daemons_doc) = doc["daemons"].as_vec() {
        let mut daemons = Vec::new();

        for daemon_doc in daemons_doc {
            let Some(running_icon) = daemon_doc["running_icon"].as_str() else {
                continue;
            };

            let Some(stopped_icon) = daemon_doc["stopped_icon"].as_str() else {
                continue;
            };

            let Some(cmd) = daemon_doc["cmd"].as_str() else {
                continue;
            };

            daemons.push(DaemonSettings {
                running_icon: running_icon.into(),
                stopped_icon: stopped_icon.into(),
                cmd: cmd.into(),
                flip_colors: daemon_doc["flip_colors"].as_bool().unwrap_or(false),
            });
        }

        if !daemons.is_empty() {
            s.sysui.daemons = Some(daemons);
        }
    }

    s
}
