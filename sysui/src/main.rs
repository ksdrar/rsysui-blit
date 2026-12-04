use blit_desktop::{
    Application, DesktopContext,
    layer::{
        Anchor as LayerAnchor, KeyboardInteractivity, Layer, LayerConfig, Margin, OutputSelector,
    },
    wgpu::{self, AlphaPreference},
};
use blit_gui::{color::Color, rectangle::Rectangle, text::FontId};
use blit_text_parley::parley::FontFamilyName;
use blit_widget::layout::flex::{self};

use crate::{
    settings::SETTINGS,
    widgets::{battery, workspaces},
};

mod macros;
mod settings;
mod state;
mod widgets;

fn main() {
    let text = blit_text_parley::Backend::default();
    let mut families = Vec::new();
    families.push(FontFamilyName::named("RecMonoLinear Nerd Font"));

    let text = text.font(FontId::default(), families);
    let config = wgpu::Config {
        clear_color: Color::TRANSPARENT,
        ..wgpu::Config::default()
    };
    let graphics = wgpu::Backend::new(text, config).alpha(AlphaPreference::PreMultiplied);

    blit_desktop::layer::run_layer::<App>(LayerConfig {
        context: DesktopContext::new(graphics),
        namespace: "rsysui-blit".into(),
        layer: Layer::Bottom,
        anchor: LayerAnchor::TOP | LayerAnchor::LEFT | LayerAnchor::RIGHT,
        size: (1920, 32),
        exclusive_zone: 32,
        margin: Margin::default(),
        keyboard: KeyboardInteractivity::None,
        output: OutputSelector::Default,
    })
    .unwrap();
}

struct App {
    workspaces: workspaces::WorkspacesWidget,
    battery: battery::BatteryWidget,
}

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

        if let Some(battery_settings) = &SETTINGS.sysui.battery {
            widgets::battery::run_background_thread(proxy.clone(), battery_settings);
        }

        Self {
            workspaces: workspaces::WorkspacesWidget {},
            battery: battery::BatteryWidget {},
        }
    }

    fn input(&mut self, _: Self::Input) {}

    fn build(&mut self, ui: blit::Ui<'_, Self::Context>) {
        let mut root = ui.layout(flex::row().align(blit_widget::layout::Align::Start));
        root.insert(Rectangle::new().background(Color::TRANSPARENT));

        root.child().build(&mut self.workspaces);

        if SETTINGS.sysui.battery.is_some() {
            root.child().build(&mut self.battery);
        }
    }
}
