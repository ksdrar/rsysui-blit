use blit::{Sides, Ui, Widget};
use blit_desktop::{
    Application, DesktopContext,
    layer::{
        Anchor as LayerAnchor, KeyboardInteractivity, Layer, LayerConfig, LayerOverrides, Margin,
        OutputLayerSettings, OutputSelector,
    },
    wgpu::{self, AlphaPreference},
};
use blit_gui::{
    color::Color,
    rectangle::Rectangle,
    style::{BorderRadius, Fill, GradientStop, LinearGradient},
    text::{FontId, HorizontalAlign, Text, TextOptions, TextStyle, VerticalAlign},
};
use blit_text_parley::parley::FontFamilyName;
use blit_widget::layout::{Align, Justify, flex};

use crate::{
    indicators::{Indicator, Message},
    settings::SETTINGS,
};

mod indicators;
mod settings;

type Context = blit_desktop::DesktopContext<blit_desktop::wgpu::Backend>;

const LEVELS_SIZE: (u32, u32) = (190, 48);
const CAPS_SIZE: (u32, u32) = (128, 128);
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

fn indicator_size(indicator: &Indicator) -> (u32, u32) {
    match indicator {
        Indicator::Levels { .. } => LEVELS_SIZE,
        Indicator::Caps(_) => CAPS_SIZE,
    }
}

fn main() {
    blit_desktop::layer::run_layer::<App, _, _>(LayerConfig {
        namespace: "ksdrar.overlays".into(),
        layer: Layer::Overlay,
        anchor: LayerAnchor::BOTTOM | LayerAnchor::LEFT,
        size: (0, 0),
        exclusive_zone: -1,
        margin: Margin::default(),
        keyboard: KeyboardInteractivity::None,
        output: OutputSelector::Default,
        make_context: || {
            let text = blit_text_parley::Backend::default();
            let families = vec![FontFamilyName::named("RecMonoLinear Nerd Font Propo")];

            let text = text.font(FontId::default(), families);
            let config = wgpu::Config {
                clear_color: Color::TRANSPARENT,
                ..wgpu::Config::default()
            };
            let graphics = wgpu::Backend::new(text, config).alpha(AlphaPreference::PreMultiplied);

            DesktopContext::new(graphics).filter_pointer_motion(true)
        },
        output_settings: |output: &blit_desktop::layer::LayerOutput| {
            let mut settings = OutputLayerSettings::default();

            settings.size = Some((LEVELS_SIZE.0, LEVELS_SIZE.1));
            settings.margin = Some(centered_margin(output_width(output), LEVELS_SIZE));

            settings
        },
    })
    .unwrap();
}

struct App {
    update: bool,
    prev_msg: Option<Message>,
    current_msg: Option<Message>,
}

impl Application for App {
    type Input = Message;
    type Graphics = blit_desktop::wgpu::Backend;
    type Context = Context;

    fn new(
        proxy: blit_desktop::EventLoopProxy<Self::Input>,
        _: blit_desktop::TaskScope<Self>,
        _: &mut Self::Context,
    ) -> Self {
        indicators::run_background_thread(proxy);

        // hide the idle overlay on the first build
        Self {
            update: true,
            prev_msg: None,
            current_msg: None,
        }
    }

    fn input(&mut self, message: Message) {
        self.current_msg = Some(message);
        self.update = true;
    }

    fn build(&mut self, mut ui: Ui<'_, Self::Context>) {
        if std::mem::take(&mut self.update) {
            apply_layer(&mut ui, self.prev_msg, self.current_msg);

            self.prev_msg = self.current_msg;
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
                root.child()
                    .item(
                        flex::item()
                            .width(LEVELS_SIZE.0 as f32)
                            .height(LEVELS_SIZE.1 as f32),
                    )
                    .build(levels_widget(icon, percent, muted));
            }
            Indicator::Caps(caps) => {
                root.child()
                    .item(
                        flex::item()
                            .width(CAPS_SIZE.0 as f32)
                            .height(CAPS_SIZE.1 as f32),
                    )
                    .build(caps_widget(caps));
            }
        }
    }
}

fn apply_layer(ui: &mut Ui<'_, Context>, prev: Option<Message>, current: Option<Message>) {
    let Some(layer) = ui.context_mut().layer() else {
        return;
    };

    match current.unwrap_or(Message::Hide) {
        Message::Hide => layer.hide(),
        Message::Show(indicator) => {
            let size = indicator_size(&indicator);
            let monitor_width = layer.output().map(output_width).unwrap_or_default();

            layer.show_with(move |output| {
                LayerOverrides::new()
                    .size(size.0, size.1)
                    .margin(centered_margin(output_width(output), size))
            });

            // show_with does nothing while visible, so resize directly when it changed
            let size_changed = match prev {
                Some(Message::Show(previous)) => indicator_size(&previous) != size,
                _ => true,
            };

            if size_changed && monitor_width > 0 {
                layer.set_size(size.0, size.1);
                layer.set_margin(centered_margin(monitor_width, size));
            }
        }
    }
}

fn levels_widget(
    icon: &'static str,
    percent: f32,
    muted: bool,
) -> impl Widget<Context, Response = ()> {
    move |ui: Ui<'_, Context>| {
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
}

fn caps_widget(caps: bool) -> impl Widget<Context, Response = ()> {
    move |ui: Ui<'_, Context>| {
        let mut container = ui.layout(flex::row().align(Align::Center).justify(Justify::Center));

        container.insert(
            Rectangle::new()
                .background(Fill::Solid(SETTINGS.colors.background.with_alpha(178)))
                .radius(BorderRadius::all(8.)),
        );

        container
            .child()
            .item(flex::item().grow())
            .build(|mut ui: Ui<'_, Context>| {
                ui.insert(
                    Text::new(if caps { "A" } else { "a" })
                        .style(TextStyle::new().size(64.).color(SETTINGS.colors.foreground))
                        .options(
                            TextOptions::new()
                                .horizontal_align(HorizontalAlign::Center)
                                .vertical_align(VerticalAlign::Center),
                        ),
                );
            });
    }
}
