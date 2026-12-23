use std::{
    collections::HashMap,
    sync::mpsc::{self, Sender},
    time::Instant,
};

use blit::{KeyRoute, KeyboardEvent, Sides, Ui, input::Key};
use blit_desktop::{
    Application, DesktopContext,
    layer::{
        Anchor as LayerAnchor, InputRegion, KeyboardInteractivity, Layer, LayerConfig,
        LayerSettingsOverrides, Margin, OutputSelector,
    },
    wgpu::{self, AlphaPreference},
};
use blit_gui::{color::Color, image::ImageHandle, rectangle::Rectangle, style::Fill, text::FontId};
use blit_text_parley::parley::FontFamilyName;
use blit_widget::{
    interact,
    layout::{Align, Justify, flex},
};

use crate::widgets::volume_control::{self, SoundAction};

mod settings;
mod widgets;

type Context = blit_desktop::DesktopContext<blit_desktop::wgpu::Backend>;

const BACKGROUND_ALPHA: u8 = 82;

fn main() {
    common::icons::init(&crate::settings::SETTINGS.icon_theme);

    blit_desktop::layer::run_layer::<App, _, _>(LayerConfig {
        namespace: "ksdrar.strata".into(),
        layer: Layer::Overlay,
        // anchored to every edge with a zero size: the compositor stretches
        // the surface to cover the whole output
        anchor: LayerAnchor::TOP | LayerAnchor::BOTTOM | LayerAnchor::LEFT | LayerAnchor::RIGHT,
        size: (0, 0),
        exclusive_zone: -1,
        input_region: InputRegion::All,
        margin: Margin::default(),
        keyboard: KeyboardInteractivity::Exclusive,
        output: OutputSelector::Default,
        make_context: |proxy, _| {
            let text = blit_text_parley::Backend::default();
            // FontId(0) is RecMono (nerd-font icons); FontId(1) is Segoe UI
            // for labels, falling back to RecMono
            let text = text
                .font(
                    FontId::default(),
                    [FontFamilyName::named("RecMonoLinear Nerd Font Propo")],
                )
                .font(
                    FontId(1),
                    [
                        FontFamilyName::named("Segoe UI"),
                        FontFamilyName::named("RecMonoLinear Nerd Font Propo"),
                    ],
                );
            let config = wgpu::Config {
                clear_color: Color::rgba(0, 0, 0, BACKGROUND_ALPHA),
                ..wgpu::Config::default()
            };
            let graphics =
                wgpu::Backend::new_pending(text, config).alpha(AlphaPreference::PreMultiplied);

            (App::new(proxy), DesktopContext::new_detached(graphics))
        },
        output_settings: |_: &blit_desktop::layer::LayerOutput| LayerSettingsOverrides::default(),
    })
    .unwrap();
}

struct App {
    input_picker: bool,
    output_picker: bool,
    sound_actions: Sender<SoundAction>,
    optimistic: HashMap<u32, (f32, Instant)>,
    icons: HashMap<String, Option<ImageHandle>>,
}

impl App {
    fn new(proxy: blit_desktop::EventLoopProxy<()>) -> Self {
        let (sound_actions, receiver) = mpsc::channel();

        volume_control::start(proxy, receiver);

        Self {
            input_picker: false,
            output_picker: false,
            sound_actions,
            optimistic: HashMap::new(),
            icons: HashMap::new(),
        }
    }
}

impl Application for App {
    type Input = ();
    type Graphics = blit_desktop::wgpu::Backend;
    type Context = Context;

    fn input(&mut self, _: Self::Input) {}

    fn build(&mut self, ui: Ui<'_, Self::Context>) {
        let mut root = ui
            .layout(flex::column().align(Align::Start).justify(Justify::Start))
            .pad(Sides::new().top(48.).left(8.));

        let quit_key = root
            .keyboard(KeyRoute::Global, |event: KeyboardEvent<'_>| {
                handle_key(event).is_some()
            })
            .and_then(handle_key);
        let press = root.interact(interact::press());

        root.insert(Rectangle::new().background(Fill::Solid(Color::rgba(
            0,
            0,
            0,
            BACKGROUND_ALPHA,
        ))));

        let snapshot = volume_control::SNAPSHOT.lock().unwrap();

        volume_control::build_widget(
            root.child()
                .item(flex::item().width(volume_control::PANEL_WIDTH))
                .ui(),
            &snapshot,
            &mut self.icons,
            &mut self.input_picker,
            &mut self.output_picker,
            &mut self.optimistic,
            &self.sound_actions,
        );

        if quit_key.is_some() || press.clicked {
            root.context_mut().quit = true;
        }
    }
}

fn handle_key(event: KeyboardEvent<'_>) -> Option<()> {
    let KeyboardEvent::Key(key) = event else {
        return None;
    };

    (key.pressed && matches!(key.key, Key::Escape)).then_some(())
}
