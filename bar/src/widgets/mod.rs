pub mod battery;
pub mod bluetooth;
pub mod cooling;
pub mod daemons;
pub mod mic;
pub mod time;
pub mod volume;
pub mod wifi;
pub mod workspaces;

use blit::Ui;
use blit_gui::{
    color::Color,
    rectangle::Rectangle,
    style::Fill,
    text::{Text, TextOptions, TextStyle},
};
use blit_widget::layout::{Align, Justify, flex};
use common::settings::ColorExt as _;

use crate::settings::SETTINGS;

type Context = blit_desktop::DesktopContext<blit_desktop::wgpu::Backend>;

pub fn status_icon(ui: Ui<'_, Context>, label: &str, active: bool) {
    let mut container = ui.layout(flex::row().align(Align::Center).justify(Justify::Center));

    container.insert(Rectangle::new().background(Fill::Solid(Color::TRANSPARENT)));

    let mut container = container
        .child()
        .item(flex::item().width(32.).height(32.))
        .ui()
        .layout(flex::row().align(Align::Center).justify(Justify::Center));

    container.insert(Rectangle::new().background(Fill::Solid(Color::TRANSPARENT)));

    container.child().item(flex::item().width(32.)).insert(
        Text::new(label)
            .style(TextStyle::new().color(if active {
                SETTINGS.colors.on_primary_container
            } else {
                SETTINGS.colors.on_primary_container.with_alpha(97)
            }))
            .options(TextOptions::new().horizontal_align(blit_gui::text::HorizontalAlign::Center)),
    );
}
