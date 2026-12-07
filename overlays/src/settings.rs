use common::settings::Colors;
use saphyr::Yaml;

nestify::nest! {
    #[derive(Debug)]*
    pub struct Settings {
        pub colors: Colors,

        pub brightness: Option<pub struct BrightnessSettings{
            pub min: usize,
            pub max: usize,
            pub steps: usize,
            pub file_path: String,
        }>,
    }
}

pub static SETTINGS: std::sync::LazyLock<Settings> = std::sync::LazyLock::new(init_settings);

fn init_settings() -> Settings {
    let doc = common::settings::get_doc();

    let mut s = Settings {
        colors: Colors::default(),
        brightness: None,
    };

    let Some(doc) = doc else {
        return s;
    };

    common::settings::get_colors(&doc, &mut s.colors);

    if let Some(doc) = doc.as_mapping_get("overlays") {
        if let Some(brightness_file_path) = doc
            .as_mapping_get("brightness")
            .and_then(|it| it.as_mapping_get("file_path").and_then(|it| it.as_str()))
            && std::fs::File::open(brightness_file_path).is_ok()
            && let Some(brightness_map) = doc.as_mapping_get("brightness")
            && let Some(brightness_min) = brightness_map
                .as_mapping_get("min")
                .and_then(Yaml::as_integer)
            && let Some(brightness_max) = brightness_map
                .as_mapping_get("max")
                .and_then(Yaml::as_integer)
            && let Some(brightness_steps) = brightness_map
                .as_mapping_get("steps")
                .and_then(Yaml::as_integer)
            && brightness_min >= 0
            && brightness_max >= 0
            && brightness_steps >= 0
        {
            s.brightness = Some(BrightnessSettings {
                min: brightness_min as usize,
                max: brightness_max as usize,
                steps: brightness_steps as usize,
                file_path: brightness_file_path.into(),
            })
        }
    }

    s
}
