use blit_gui::color::Color;
use saphyr::{LoadableYamlNode, Yaml};

/// parses `#RGB`, `#RGBA`, `#RRGGBB` or `#RRGGBBAA`; the leading `#` is optional
pub fn color_from_hex_str(hex: &str) -> Option<Color> {
    let hex = hex.strip_prefix('#').unwrap_or(hex).as_bytes();
    let nibble = |byte: u8| match byte {
        b'0'..=b'9' => Some(byte - b'0'),
        b'a'..=b'f' => Some(byte - b'a' + 10),
        b'A'..=b'F' => Some(byte - b'A' + 10),
        _ => None,
    };
    let byte = |index: usize| Some(nibble(hex[index])? << 4 | nibble(hex[index + 1])?);
    match hex.len() {
        3 => Some(Color::rgb(
            nibble(hex[0])? * 17,
            nibble(hex[1])? * 17,
            nibble(hex[2])? * 17,
        )),
        4 => Some(Color::rgba(
            nibble(hex[0])? * 17,
            nibble(hex[1])? * 17,
            nibble(hex[2])? * 17,
            nibble(hex[3])? * 17,
        )),
        6 => Some(Color::rgb(byte(0)?, byte(2)?, byte(4)?)),
        8 => Some(Color::rgba(byte(0)?, byte(2)?, byte(4)?, byte(6)?)),
        _ => None,
    }
}

/// returns a copy of the color with the given alpha, where 0 is transparent and 255 is opaque
pub trait ColorExt {
    fn with_alpha(self, alpha: u8) -> Color;
}

impl ColorExt for Color {
    fn with_alpha(self, alpha: u8) -> Color {
        Color::rgba(self.red, self.green, self.blue, alpha)
    }
}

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
            color_from_hex_str(accent).expect("colors.accent must be format a hex color");
    }
    if let Some(foreground) = doc.as_mapping_get("foreground").and_then(Yaml::as_str) {
        colors.foreground =
            color_from_hex_str(foreground).expect("colors.foreground must be format a hex color");
    }
    if let Some(background) = doc.as_mapping_get("background").and_then(Yaml::as_str) {
        colors.background =
            color_from_hex_str(background).expect("colors.background must be format a hex color");
    }
    if let Some(primary_container) = doc
        .as_mapping_get("primary_container")
        .and_then(Yaml::as_str)
    {
        colors.primary_container = color_from_hex_str(primary_container)
            .expect("colors.primary_container must be format a hex color");
    }
    if let Some(on_primary_container) = doc
        .as_mapping_get("on_primary_container")
        .and_then(Yaml::as_str)
    {
        colors.on_primary_container = color_from_hex_str(on_primary_container)
            .expect("colors.on_primary_container must be format a hex color");
    }
    if let Some(outline) = doc.as_mapping_get("outline").and_then(Yaml::as_str) {
        colors.outline =
            color_from_hex_str(outline).expect("colors.outline must be format a hex color");
    }
    if let Some(error_container) = doc.as_mapping_get("error_container").and_then(Yaml::as_str) {
        colors.error_container = color_from_hex_str(error_container)
            .expect("colors.error_container must be format a hex color");
    }
    if let Some(on_error_container) = doc
        .as_mapping_get("on_error_container")
        .and_then(Yaml::as_str)
    {
        colors.on_error_container = color_from_hex_str(on_error_container)
            .expect("colors.on_error_container must be format a hex color");
    }
}
