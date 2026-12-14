use blit::{Sides, Ui};
use blit_desktop::{
    Application, DesktopContext,
    layer::{
        Anchor as LayerAnchor, InputRegion, KeyboardInteractivity, Layer, LayerConfig,
        LayerSettingsOverrides, Margin, OutputSelector,
    },
    wgpu::{self, AlphaPreference},
};
use blit_gui::{
    color::Color,
    rectangle::Rectangle,
    style::{Border, BorderRadius, Fill, GradientStop, LinearGradient},
    text::{FontId, HorizontalAlign, Text, TextOptions, TextStyle, VerticalAlign},
};
use blit_text_parley::parley::FontFamilyName;
use blit_widget::layout::{Align, Justify, flex};
use common::settings::ColorExt as _;

use crate::{
    indicators::{Indicator, Message},
    settings::SETTINGS,
};

mod indicators;
mod settings;

type Context = blit_desktop::DesktopContext<blit_desktop::wgpu::Backend>;

const LEVELS_SIZE: (u32, u32) = (190, 48);
const CAPS_SIZE: (u32, u32) = (128, 128);
/// the surface never resizes: widest widget width by tallest widget height,
/// and the input region is adapted to the widget that is showing instead
const SURFACE_SIZE: (u32, u32) = (LEVELS_SIZE.0, CAPS_SIZE.1);
const BOTTOM_MARGIN: i32 = 64;

fn output_width(output: &blit_desktop::layer::LayerOutput) -> u32 {
    output
        .logical_size
        .map(|it| it.0 as u32)
        .unwrap_or_default()
}

fn centered_margin(monitor_width: u32, size: (u32, u32)) -> Margin {
    Margin {
        top: 0,
        right: 0,
        bottom: BOTTOM_MARGIN,
        left: ((monitor_width as i32 - size.0 as i32) / 2).max(0),
    }
}

fn main() {
    blit_desktop::layer::run_layer::<App, _, _>(LayerConfig {
        namespace: "ksdrar.overlays".into(),
        layer: Layer::Overlay,
        anchor: LayerAnchor::BOTTOM | LayerAnchor::LEFT,
        size: (SURFACE_SIZE.0, SURFACE_SIZE.1),
        exclusive_zone: -1,
        input_region: InputRegion::Empty,
        margin: Margin::default(),
        keyboard: KeyboardInteractivity::None,
        output: OutputSelector::Default,
        make_context: |proxy, _| {
            let text = blit_text_parley::Backend::default();
            let families = vec![FontFamilyName::named("RecMonoLinear Nerd Font Propo")];

            let text = text.font(FontId::default(), families);
            let config = wgpu::Config {
                clear_color: Color::TRANSPARENT,
                ..wgpu::Config::default()
            };
            let graphics =
                wgpu::Backend::new_pending(text, config).alpha(AlphaPreference::PreMultiplied);

            indicators::run_background_thread(proxy);

            (
                // hide the idle overlay on the first build
                App {
                    update: true,
                    input_region: InputRegion::Empty,
                    current_msg: None,
                },
                DesktopContext::new_detached(graphics),
            )
        },
        output_settings: |output: &blit_desktop::layer::LayerOutput| {
            LayerSettingsOverrides::default()
                .size(SURFACE_SIZE.0, SURFACE_SIZE.1)
                .margin(centered_margin(output_width(output), SURFACE_SIZE))
        },
    })
    .unwrap();
}

struct App {
    update: bool,
    input_region: InputRegion,
    current_msg: Option<Message>,
}

impl Application for App {
    type Input = Message;
    type Graphics = blit_desktop::wgpu::Backend;
    type Context = Context;

    fn input(&mut self, message: Message) {
        self.current_msg = Some(message);
        self.update = true;
    }

    fn build(&mut self, mut ui: Ui<'_, Self::Context>) {
        if std::mem::take(&mut self.update) {
            self.apply_layer(&mut ui);
        }

        let Some(Message::Show(indicator)) = self.current_msg else {
            return;
        };

        let mut root = ui.layout(flex::row().align(Align::End).justify(Justify::Center));

        match indicator {
            Indicator::Levels {
                icon,
                percent,
                muted,
            } => {
                levels_widget(
                    root.child()
                        .item(
                            flex::item()
                                .width(LEVELS_SIZE.0 as f32)
                                .height(LEVELS_SIZE.1 as f32),
                        )
                        .ui(),
                    icon,
                    percent,
                    muted,
                );
            }
            Indicator::Caps(caps) => {
                caps_widget(
                    root.child()
                        .item(
                            flex::item()
                                .width(CAPS_SIZE.0 as f32)
                                .height(CAPS_SIZE.1 as f32),
                        )
                        .ui(),
                    caps,
                );
            }
        }
    }
}

impl App {
    fn apply_layer(&mut self, ui: &mut Ui<'_, Context>) {
        let Some(layer) = ui.context_mut().layer() else {
            return;
        };

        match self.current_msg.unwrap_or(Message::Hide) {
            Message::Hide => {
                layer.hide();

                if self.input_region != InputRegion::Empty {
                    self.input_region = InputRegion::Empty;
                    layer.set_input_region(InputRegion::Empty);
                }
            }
            Message::Show(indicator) => {
                layer.show();

                let region = input_region_for(indicator);

                if self.input_region != region {
                    self.input_region = region.clone();
                    layer.set_input_region(region);
                }
            }
        }
    }
}

/// the rect of each widget inside the fixed surface: the levels bar spans the
/// full width along the bottom, the caps square is centered horizontally
fn input_region_for(indicator: Indicator) -> InputRegion {
    match indicator {
        Indicator::Levels { .. } => InputRegion::rect(
            0,
            (SURFACE_SIZE.1 - LEVELS_SIZE.1) as i32,
            LEVELS_SIZE.0 as i32,
            LEVELS_SIZE.1 as i32,
        ),
        Indicator::Caps(_) => InputRegion::rect(
            ((SURFACE_SIZE.0 - CAPS_SIZE.0) / 2) as i32,
            0,
            CAPS_SIZE.0 as i32,
            CAPS_SIZE.1 as i32,
        ),
    }
}
fn levels_widget(ui: Ui<'_, Context>, icon: &'static str, percent: f32, muted: bool) {
    let mut container = ui
        .layout(
            flex::row()
                .align(Align::Center)
                .justify(Justify::Start)
                .gap(16.),
        )
        .pad(Sides::x(16.));

    container.insert(
        Rectangle::new()
            .background(Fill::Solid(SETTINGS.colors.background.with_alpha(178)))
            .border(Border::solid(
                1.0,
                SETTINGS.colors.foreground.with_alpha(26),
            ))
            .radius(BorderRadius::all(8.)),
    );

    // fixed width so the bar does not shift between icons
    container
        .child()
        .item(flex::item().width(16.).height(48.))
        .insert(
            Text::new(icon)
                .style(TextStyle::new().size(18.).color(SETTINGS.colors.foreground))
                .options(
                    TextOptions::new()
                        .horizontal_align(HorizontalAlign::Center)
                        .vertical_align(VerticalAlign::Center),
                ),
        );

    let accent = if muted {
        SETTINGS.colors.outline.with_alpha(204)
    } else {
        SETTINGS.colors.accent
    };
    let track = SETTINGS.colors.outline.with_alpha(26);
    let percent = percent.clamp(0., 1.);

    let stops = if percent <= 0.0 {
        [
            GradientStop::new(0.0, track),
            GradientStop::new(0.5, track),
            GradientStop::new(1.0, track),
        ]
    } else if percent >= 1.0 {
        [
            GradientStop::new(0.0, accent),
            GradientStop::new(0.5, accent),
            GradientStop::new(1.0, accent),
        ]
    } else {
        [
            GradientStop::new(0.0, accent),
            GradientStop::new(percent, accent),
            GradientStop::new(percent + (1.0 - percent) * 0.001, track),
        ]
    };

    container
        .child()
        .item(flex::item().width(126.).height(4.))
        .insert(
            Rectangle::new()
                .background(Fill::LinearGradient(LinearGradient::new(&stops)))
                .radius(BorderRadius::all(2.)),
        );
}

fn caps_widget(ui: Ui<'_, Context>, caps: bool) {
    let mut container = ui.layout(flex::row().align(Align::Center).justify(Justify::Center));

    container.insert(
        Rectangle::new()
            .background(Fill::Solid(SETTINGS.colors.background.with_alpha(178)))
            .border(Border::solid(
                1.0,
                SETTINGS.colors.foreground.with_alpha(26),
            ))
            .radius(BorderRadius::all(8.)),
    );

    container.child().item(flex::item().grow()).ui().insert(
        Text::new(if caps { "A" } else { "a" })
            .style(TextStyle::new().size(64.).color(SETTINGS.colors.foreground))
            .options(
                TextOptions::new()
                    .horizontal_align(HorizontalAlign::Center)
                    .vertical_align(VerticalAlign::Center),
            ),
    );
}
