use common::settings::Colors;
use saphyr::Yaml;

nestify::nest! {
    #[derive(Debug)]*
    pub struct Settings {
        pub colors: Colors,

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
    }
}

pub static SETTINGS: std::sync::LazyLock<Settings> = std::sync::LazyLock::new(init_settings);

fn init_settings() -> Settings {
    let doc = common::settings::get_doc();

    let mut s = Settings {
        colors: Colors::default(),
        battery: None,
        cooling: None,
        volume: None,
        mic: None,
        daemons: None,
    };

    let Some(doc) = doc else {
        return s;
    };

    common::settings::get_colors(&doc, &mut s.colors);

    if let Some(doc) = doc.as_mapping_get("bar") {
        if let Some(battery_map) = doc.as_mapping_get("battery")
            && let Some(battery_status_path) = battery_map
                .as_mapping_get("status_path")
                .and_then(Yaml::as_str)
            && std::fs::File::open(battery_status_path).is_ok()
            && let Some(battery_capacity_path) = battery_map
                .as_mapping_get("capacity_path")
                .and_then(Yaml::as_str)
            && std::fs::File::open(battery_capacity_path).is_ok()
        {
            s.battery = Some(BatterySettings {
                status_path: battery_status_path.into(),
                capacity_path: battery_capacity_path.into(),
                threshold_path: if let Some(battery_threshold_path) = battery_map
                    .as_mapping_get("threshold_path")
                    .and_then(Yaml::as_str)
                    && std::fs::File::open(battery_threshold_path).is_ok()
                {
                    Some(battery_threshold_path.into())
                } else {
                    None
                },
            })
        }

        if let Some(cooling_hwmon_path) = doc
            .as_mapping_get("cooling")
            .and_then(|it| it.as_mapping_get("hwmon_path").and_then(Yaml::as_str))
            .filter(|p| std::fs::File::open(p).is_ok())
        {
            s.cooling = Some(CoolingSettings {
                hwmon_path: cooling_hwmon_path.into(),
            })
        }

        if let Some(volume_scrollable) = doc
            .as_mapping_get("volume")
            .and_then(|it| it.as_mapping_get("scrollable").and_then(Yaml::as_bool))
        {
            s.volume = Some(VolumeSettings {
                scrollable: volume_scrollable,
            })
        }

        if let Some(mic_alert) = doc
            .as_mapping_get("mic")
            .and_then(|it| it.as_mapping_get("alert").and_then(Yaml::as_bool))
        {
            s.mic = Some(Mic { alert: mic_alert })
        }

        if let Some(daemons_doc) = doc
            .as_mapping_get("daemons")
            .and_then(|it| it.as_mapping_get("daemons").and_then(Yaml::as_vec))
        {
            let mut daemons = Vec::new();

            for daemon_doc in daemons_doc {
                let Some(running_icon) = daemon_doc
                    .as_mapping_get("running_icon")
                    .and_then(|it| it.as_str())
                else {
                    continue;
                };

                let Some(stopped_icon) = daemon_doc
                    .as_mapping_get("stopped_icon")
                    .and_then(|it| it.as_str())
                else {
                    continue;
                };

                let Some(cmd) = daemon_doc.as_mapping_get("cmd").and_then(|it| it.as_str()) else {
                    continue;
                };

                daemons.push(DaemonSettings {
                    running_icon: running_icon.into(),
                    stopped_icon: stopped_icon.into(),
                    cmd: cmd.into(),
                    flip_colors: daemon_doc
                        .as_mapping_get("flip_colors")
                        .and_then(|it| it.as_bool())
                        .unwrap_or(false),
                });
            }

            if !daemons.is_empty() {
                s.daemons = Some(daemons);
            }
        }
    }

    s
}
