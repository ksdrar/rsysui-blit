use blit_gui::color::Color;
use saphyr::{LoadableYamlNode, Yaml};

pub fn get_doc<'a>() -> Option<saphyr::Yaml<'a>> {
    std::fs::read_to_string(format!(
        "{}/.config/ksdrar.yaml",
        std::env::var("HOME").unwrap()
    ))
    .ok()
    .and_then(|it| saphyr::Yaml::load_from_str(&it).ok())
    .and_then(|it| it.into_iter().next())
}

#[derive(Debug)]
pub struct Colors {
    pub accent: Color,
    pub foreground: Color,
    pub background: Color,
    pub primary_container: Color,
    pub on_primary_container: Color,
    pub outline: Color,
    pub error_container: Color,
    pub on_error_container: Color,
}

impl Default for Colors {
    fn default() -> Self {
        Self {
            accent: Color::rgb(0, 0, 255),
            foreground: Color::rgb(255, 255, 255),
            background: Color::rgb(0, 0, 0),
            primary_container: Color::rgb(0, 0, 0),
            on_primary_container: Color::rgb(255, 255, 255),
            outline: Color::rgb(128, 128, 128),
            error_container: Color::rgb(255, 0, 0),
            on_error_container: Color::rgb(0, 0, 0),
        }
    }
}

pub fn get_colors(doc: &saphyr::Yaml, colors: &mut Colors) {
    let Some(doc) = doc.as_mapping_get("colors") else {
        return;
    };

    if let Some(accent) = doc.as_mapping_get("accent").and_then(Yaml::as_str) {
        colors.accent =
            Color::from_hex_str(accent).expect("colors.accent must be format a hex color");
    }
    if let Some(foreground) = doc.as_mapping_get("foreground").and_then(Yaml::as_str) {
        colors.foreground =
            Color::from_hex_str(foreground).expect("colors.foreground must be format a hex color");
    }
    if let Some(background) = doc.as_mapping_get("background").and_then(Yaml::as_str) {
        colors.background =
            Color::from_hex_str(background).expect("colors.background must be format a hex color");
    }
    if let Some(primary_container) = doc
        .as_mapping_get("primary_container")
        .and_then(Yaml::as_str)
    {
        colors.primary_container = Color::from_hex_str(primary_container)
            .expect("colors.primary_container must be format a hex color");
    }
    if let Some(on_primary_container) = doc
        .as_mapping_get("on_primary_container")
        .and_then(Yaml::as_str)
    {
        colors.on_primary_container = Color::from_hex_str(on_primary_container)
            .expect("colors.on_primary_container must be format a hex color");
    }
    if let Some(outline) = doc.as_mapping_get("outline").and_then(Yaml::as_str) {
        colors.outline =
            Color::from_hex_str(outline).expect("colors.outline must be format a hex color");
    }
    if let Some(error_container) = doc.as_mapping_get("error_container").and_then(Yaml::as_str) {
        colors.error_container = Color::from_hex_str(error_container)
            .expect("colors.error_container must be format a hex color");
    }
    if let Some(on_error_container) = doc
        .as_mapping_get("on_error_container")
        .and_then(Yaml::as_str)
    {
        colors.on_error_container = Color::from_hex_str(on_error_container)
            .expect("colors.on_error_container must be format a hex color");
    }
}
