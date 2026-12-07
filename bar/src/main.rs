use blit::{Corners, Sides};
use blit_desktop::{
    Application, DesktopContext,
    layer::{
        Anchor as LayerAnchor, KeyboardInteractivity, Layer, LayerMultiConfig, LayerWindow, Margin,
        OutputSelector,
    },
    wgpu::{self, AlphaPreference},
};
use blit_gui::{color::Color, rectangle::Rectangle, text::FontId};
use blit_text_parley::parley::FontFamilyName;
use blit_widget::layout::flex::{self};

use crate::{settings::SETTINGS, state::STATE};

mod settings;
mod state;
mod widgets;

fn main() {
    blit_desktop::layer::run_layer_multi::<App, _>(LayerMultiConfig {
        namespace: "rsysui-blit".into(),
        layer: Layer::Bottom,
        anchor: LayerAnchor::TOP | LayerAnchor::LEFT | LayerAnchor::RIGHT,
        size: (0, 0),
        exclusive_zone: 32,
        margin: Margin {
            top: 8,
            right: 0,
            bottom: 8,
            left: 0,
        },
        keyboard: KeyboardInteractivity::None,
        output: OutputSelector::All,
        make_context: |output: &blit_desktop::layer::LayerOutput| {
            if let Some(name) = &output.name {
                eprintln!("layer on {name}");
            }

            let text = blit_text_parley::Backend::default();
            let mut families = Vec::new();
            families.push(FontFamilyName::named("RecMonoLinear Nerd Font Propo"));

            let text = text.font(FontId::default(), families);
            let config = wgpu::Config {
                clear_color: Color::TRANSPARENT,
                ..wgpu::Config::default()
            };
            let graphics = wgpu::Backend::new(text, config).alpha(AlphaPreference::PreMultiplied);

            LayerWindow::new(DesktopContext::new(graphics)).size(
                output
                    .logical_size
                    .as_ref()
                    .map(|it| it.0)
                    .unwrap_or_default() as u32,
                32,
            )
        },
    })
    .unwrap();
}

struct App {}

impl Application for App {
    type Input = ();
    type Graphics = blit_desktop::wgpu::Backend;
    type Context = blit_desktop::DesktopContext<blit_desktop::wgpu::Backend>;

    fn new(
        proxy: blit_desktop::EventLoopProxy<Self::Input>,
        _: blit_desktop::TaskScope<Self>,
        _: &mut Self::Context,
    ) -> Self {
        widgets::workspaces::run_background_thread(proxy.clone());

        widgets::volume::run_background_thread(proxy.clone());
        widgets::wifi::run_background_thread(proxy.clone());
        widgets::bluetooth::run_background_thread(proxy.clone());

        if SETTINGS.cooling.is_some() {
            widgets::cooling::run_background_thread(proxy.clone());
        }

        if SETTINGS.mic.is_some() {
            widgets::mic::run_background_thread(proxy.clone());
        }

        if let Some(daemons) = &SETTINGS.daemons {
            widgets::daemons::run_background_thread(proxy.clone(), daemons);
        }

        if let Some(battery_settings) = &SETTINGS.battery {
            widgets::battery::run_background_thread(proxy.clone(), battery_settings);
        }

        widgets::time::run_background_thread(proxy.clone());

        Self {}
    }

    fn input(&mut self, _: Self::Input) {}

    fn build(&mut self, ui: blit::Ui<'_, Self::Context>) {
        let state = STATE.lock().unwrap();

        let mut root = ui
            .layout(
                flex::row()
                    .align(blit_widget::layout::Align::Start)
                    .justify(blit_widget::layout::Justify::SpaceBetween),
            )
            .pad(Sides::x(8.));
        root.insert(Rectangle::new().background(Color::TRANSPARENT));

        root.child()
            .build(widgets::workspaces::build_widget(&state.workspaces));

        let mut right_side = root.child().layout(flex::row().gap(8.));

        if let Some(daemons) = &SETTINGS.daemons {
            right_side
                .child()
                .build(widgets::daemons::build_widget(daemons, &state.daemons));
        }

        if SETTINGS.cooling.is_some() {
            right_side
                .child()
                .build(widgets::cooling::build_widget(&state.cooling));
        }

        if SETTINGS.mic.is_some() {
            right_side
                .child()
                .build(widgets::mic::build_widget(&state.mic));
        }

        {
            let mut container = right_side
                .child()
                .layout(flex::row().align(blit_widget::layout::Align::End).gap(2.))
                .pad(Sides::x(8.));

            container.insert(
                Rectangle::new()
                    .background(SETTINGS.colors.primary_container)
                    .radius(Corners::all(16.)),
            );

            container
                .child()
                .build(widgets::volume::build_widget(&state.volume));
            container
                .child()
                .build(widgets::wifi::build_widget(&state.wifi));
            container
                .child()
                .build(widgets::bluetooth::build_widget(&state.bluetooth));
        }

        if SETTINGS.battery.is_some() {
            right_side
                .child()
                .build(widgets::battery::build_widget(&state.battery));
        }

        right_side
            .child()
            .build(widgets::time::build_widget(&state.time));
    }
}
