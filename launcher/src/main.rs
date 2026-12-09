use std::{
    collections::{HashMap, HashSet},
    sync::{
        Arc, Mutex,
        mpsc::{self, Receiver, Sender},
    },
};

use blit::{Constraints, KeyboardEvent, Sides, Size, Ui, input::Key};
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
    image::{Image, ImageData, ImageFit, ImageHandle},
    rectangle::Rectangle,
    style::{Border, BorderRadius, Fill},
    text::{FontId, Text, TextOptions, TextOverflow, TextStyle, VerticalAlign},
};
use blit_gui_widget::text_input::{Edit, TextInput, TextInputState, default_keymap};
use blit_text_parley::parley::FontFamilyName;
use blit_widget::{
    interact,
    layout::{Align, Justify, flex},
    scroll::{ScrollList, ScrollListState},
};

use crate::{
    icons::Icon,
    plugins::{
        ComboKey, Entry, ExecuteResult, Match, MatchResult, MatchScore, Plugin, Row,
        applications::ApplicationsPlugin, custom_commands::CustomCommandsPlugin, rink::RinkPlugin,
        shell::ShellPlugin, sinks::SinksPlugin,
    },
    settings::SETTINGS,
};

mod icons;
mod lock;
mod plugins;
mod settings;

type Context = blit_desktop::DesktopContext<blit_desktop::wgpu::Backend>;

const WIDTH: u32 = 700;
const INPUT_HEIGHT: u32 = 56;

fn main() {
    let Some(_guard) = lock::acquire().expect("could not acquire launcher lock") else {
        println!("Another instance of ksdrar.launcher is already running");
        return;
    };

    icons::init();

    blit_desktop::layer::run_layer::<App, _, _>(LayerConfig {
        namespace: "ksdrar.launcher".into(),
        layer: Layer::Overlay,
        anchor: LayerAnchor::TOP | LayerAnchor::LEFT,
        size: (0, 0),
        exclusive_zone: -1,
        input_region: InputRegion::rect(0, 0, WIDTH as i32, INPUT_HEIGHT as i32),
        margin: Margin::default(),
        keyboard: KeyboardInteractivity::Exclusive,
        output: OutputSelector::Default,
        make_context: || {
            let text = blit_text_parley::Backend::default();
            let families = vec![
                FontFamilyName::named("Segoe UI"),
                FontFamilyName::named("RecMonoLinear Nerd Font Propo"),
            ];

            let text = text.font(FontId::default(), families).font(
                FontId(1),
                [FontFamilyName::named("RecMonoLinear Nerd Font Propo")],
            );
            let config = wgpu::Config {
                clear_color: Color::TRANSPARENT,
                ..wgpu::Config::default()
            };
            let graphics = wgpu::Backend::new(text, config).alpha(AlphaPreference::PreMultiplied);

            DesktopContext::new(graphics).filter_pointer_motion(true)
        },

        output_settings: |output: &blit_desktop::layer::LayerOutput| {
            let (monitor_width, monitor_height) = output_size(output);

            let width = WIDTH;
            let top = window_top(monitor_height);

            LayerSettingsOverrides::default()
                .size(width, max_height(monitor_height))
                .margin(Margin {
                    top,
                    right: 0,
                    bottom: 0,
                    left: ((monitor_width as i32 - width as i32) / 2).max(0),
                })
        },
    })
    .unwrap();
}

fn output_size(output: &blit_desktop::layer::LayerOutput) -> (u32, u32) {
    match output.logical_size {
        Some((width, height)) => (width.max(0) as u32, height.max(0) as u32),
        None => (0, 0),
    }
}

fn window_top(monitor_height: u32) -> i32 {
    (monitor_height as i32 / 2 - 200).max(0)
}

fn max_height(monitor_height: u32) -> u32 {
    (monitor_height as i32 - window_top(monitor_height) - 64).max(INPUT_HEIGHT as i32 + 1) as u32
}

fn monitor_height<S>(ui: &mut Ui<'_, Context, S>) -> u32 {
    let output = ui.context_mut().layer().and_then(|layer| layer.output());

    output.map(output_size).unwrap_or((0, 0)).1
}

struct State {
    selected: usize,
    total_matches: usize,
    matches: Vec<(Arc<Mutex<dyn Plugin>>, Match)>,
    rows: Arc<Vec<VisualRow>>,
    generation: u64,
}

enum Message {
    Input(String),
    Refresh,
}

#[derive(Clone, Copy)]
enum Action {
    MoveUp,
    MoveDown,
    ExecuteIndex(usize),
    Combo(char),
    Quit,
}

enum VisualRow {
    Group(String),
    Entry {
        plugin: Arc<Mutex<dyn Plugin>>,
        entry: Entry,
        flat: usize,
    },
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
struct IconKey {
    icon: Arc<Icon>,
    size: u32,
}

struct IconStore {
    handles: HashMap<IconKey, ImageHandle>,
    requested: HashSet<IconKey>,
    data: Arc<Mutex<HashMap<IconKey, ImageData>>>,
    sender: Sender<IconKey>,
}

#[derive(Default)]
struct RowCache {
    key: (u64, u32),
    rows: HashMap<usize, Row>,
}

struct App {
    input: TextInputState,
    state: Arc<Mutex<State>>,
    sender: Sender<Message>,
    scroll: ScrollListState<f32>,
    icons: IconStore,
    row_cache: RowCache,
    input_region_height: u32,
    pending_scroll: bool,
}

impl Application for App {
    type Input = ();
    type Graphics = blit_desktop::wgpu::Backend;
    type Context = Context;

    fn new(
        proxy: blit_desktop::EventLoopProxy<Self::Input>,
        _: blit_desktop::TaskScope<Self>,
        _: &mut Self::Context,
    ) -> Self {
        let state = Arc::new(Mutex::new(State {
            selected: 0,
            total_matches: 0,
            matches: Vec::new(),
            rows: Arc::new(Vec::new()),
            generation: 0,
        }));

        let (sender, receiver) = mpsc::channel();

        let plugins = vec![
            plugin(ApplicationsPlugin::init()),
            plugin(RinkPlugin::init()),
            plugin(ShellPlugin::init()),
            plugin(CustomCommandsPlugin::init()),
            plugin(SinksPlugin::init()),
        ];

        let icon_data = Arc::new(Mutex::new(HashMap::new()));
        let (icon_sender, icon_receiver) = mpsc::channel();

        run_icon_worker(icon_data.clone(), icon_receiver, proxy.clone());
        run_matcher(state.clone(), receiver, plugins, proxy);

        Self {
            input: TextInputState::new(),
            state,
            sender,
            scroll: ScrollListState::default(),
            icons: IconStore {
                handles: HashMap::new(),
                requested: HashSet::new(),
                data: icon_data,
                sender: icon_sender,
            },
            row_cache: RowCache::default(),
            input_region_height: INPUT_HEIGHT,
            pending_scroll: false,
        }
    }

    fn input(&mut self, _: Self::Input) {}

    fn build(&mut self, ui: Ui<'_, Self::Context>) {
        let mut root = ui.layout(flex::column().align(Align::Center).justify(Justify::Start));

        let action = root.interact(interact::keyboard(handle_key));

        self.apply_action(&mut root, action);

        let (rows, selected, generation) = {
            let state = self.state.lock().unwrap();

            (state.rows.clone(), state.selected, state.generation)
        };

        let list_height: f32 = rows.iter().map(row_height).sum();

        let content_height = if rows.is_empty() {
            INPUT_HEIGHT as f32
        } else {
            INPUT_HEIGHT as f32 + list_height + 8.0
        } as u32;

        let height = content_height.min(max_height(monitor_height(&mut root)));

        let width = WIDTH as f32;

        let icon_scale = layer_scale(&mut root);

        if self.row_cache.key != (generation, icon_scale) {
            self.row_cache.key = (generation, icon_scale);
            self.row_cache.rows.clear();
        }

        let mut container = root
            .child()
            .item(flex::item().width(width).height(height as f32))
            .layout(flex::column().align(Align::Stretch));

        container.insert(
            Rectangle::new()
                .background(Fill::Solid(SETTINGS.colors.background.with_alpha(178)))
                .border(Border::solid(
                    1.0,
                    SETTINGS.colors.foreground.with_alpha(26),
                ))
                .radius(BorderRadius::all(8.0)),
        );

        self.update_input_region(&mut container, height);

        let input_state = &mut self.input;

        let response = container
            .child()
            // one pixel shorter than the input section: the divider takes the last row,
            // lining up with the container border drawn inside the empty window
            .item(flex::item().height(INPUT_HEIGHT as f32 - 1.0))
            .layout(flex::row().align(Align::Center))
            .pad(Sides::x(16.0))
            .child()
            .item(flex::item().grow())
            .build(|mut ui: Ui<'_, Context>| {
                if !ui.focused() {
                    ui.focus();
                    ui.request_frame();
                }

                ui.build(
                    TextInput::new(input_state)
                        .keymap(launcher_keymap)
                        .style(
                            TextStyle::new()
                                .size(16.0)
                                .color(SETTINGS.colors.foreground),
                        )
                        .placeholder("Search something")
                        .placeholder_color(SETTINGS.colors.foreground.with_alpha(102))
                        .selection_background(SETTINGS.colors.accent)
                        .cursor_background(SETTINGS.colors.accent),
                )
            });

        if response.changed {
            let text = self.input.value().to_string();

            self.query(text);
        }

        if response.submitted {
            self.execute_selected(&mut container);
        }

        if rows.is_empty() {
            return;
        }

        if self.pending_scroll {
            self.pending_scroll = false;

            if let Some(target) = rows
                .iter()
                .position(|row| matches!(row, VisualRow::Entry { flat, .. } if *flat == selected))
            {
                if target + 1 == rows.len() {
                    let viewport = height as f32 - INPUT_HEIGHT as f32 - 8.0;
                    let (first, within) = self.scroll.position();
                    let current: f32 = rows[..first.min(rows.len())]
                        .iter()
                        .map(row_height)
                        .sum::<f32>()
                        + within;
                    let total: f32 = rows.iter().map(row_height).sum();
                    let delta = (total - viewport).max(0.0) - current;

                    if delta > 0.0 {
                        self.scroll.scroll_by(delta);
                    }
                } else {
                    let (first, within) = self.scroll.position();
                    let viewport = height as f32 - INPUT_HEIGHT as f32 - 8.0;

                    // only rows that are entirely inside the viewport count as visible
                    let mut remaining = viewport;
                    let mut offset = within;
                    let mut last: Option<usize> = None;
                    let mut index = first;

                    while index < rows.len() {
                        let extent = row_height(&rows[index]);
                        let visible = (extent - offset).max(0.0);
                        let fully = offset == 0.0 && visible <= remaining;

                        if !fully {
                            break;
                        }

                        remaining -= visible;
                        last = Some(index);
                        index += 1;
                        offset = 0.0;
                    }

                    let visible = target >= first && last.is_some_and(|last| target <= last);

                    if !visible {
                        // the first entry brings its group header back into view
                        let scroll_target = if target <= 1 { 0 } else { target };

                        self.scroll.scroll_to(scroll_target, 0.0);
                    }
                }
            }
        }

        let mut clicked: Option<usize> = None;

        {
            container.child().item(flex::item().height(1.0)).insert(
                Rectangle::new().background(Fill::Solid(SETTINGS.colors.foreground.with_alpha(26))),
            );

            let mut list_ui = container
                .child()
                .item(flex::item().grow())
                .layout(flex::column().align(Align::Stretch));

            let scroll = &mut self.scroll;
            let icons = &mut self.icons;
            let row_cache = &mut self.row_cache.rows;

            let mut list = ScrollList::new(scroll)
                .count(rows.len())
                .begin(list_ui.child().item(flex::item().grow()));

            while let Some((index, ui)) = list.next() {
                match &rows[index] {
                    VisualRow::Group(name) => build_group(ui, name),
                    VisualRow::Entry {
                        plugin,
                        entry,
                        flat,
                    } => {
                        let row = row_cache.entry(*flat).or_insert_with(|| {
                            plugin.lock().unwrap().row(*entry, icon_scale as usize)
                        });

                        if let Some(flat) =
                            build_entry(ui, row, *flat, *flat == selected, icons, icon_scale)
                        {
                            clicked = Some(flat);
                        }
                    }
                }
            }
        }

        container
            .child()
            .item(flex::item().height(8.0))
            .insert(Rectangle::new().background(Color::TRANSPARENT));

        if let Some(index) = clicked {
            self.execute_index(&mut container, index);
        }
    }
}

impl App {
    /// the surface is fixed at WIDTH x max height, but only the container at its top
    /// (text field plus any rows) should receive pointer input; the rest passes through
    fn update_input_region<S>(&mut self, ui: &mut Ui<'_, Context, S>, height: u32) {
        if self.input_region_height == height {
            return;
        }

        self.input_region_height = height;

        if let Some(layer) = ui.context_mut().layer() {
            layer.set_input_region(InputRegion::rect(0, 0, WIDTH as i32, height as i32));
        }
    }

    fn query(&mut self, text: String) {
        {
            let mut state = self.state.lock().unwrap();

            state.selected = 0;
        }

        self.scroll.jump_to(0, 0.0);

        _ = self.sender.send(Message::Input(text));
    }

    fn move_selection(&mut self, delta: isize) {
        let mut state = self.state.lock().unwrap();

        if state.total_matches == 0 {
            return;
        }

        let total = state.total_matches as isize;

        state.selected = ((state.selected as isize + delta).rem_euclid(total)) as usize;

        drop(state);

        self.pending_scroll = true;
    }

    fn selected_entry(&self) -> Option<(Arc<Mutex<dyn Plugin>>, Entry)> {
        let state = self.state.lock().unwrap();

        find_entry(&state.matches, state.selected)
    }

    fn execute_selected<S>(&mut self, ui: &mut Ui<'_, Context, S>) {
        if let Some((plugin, entry)) = self.selected_entry() {
            let result = plugin.lock().unwrap().execute_entry(entry);

            self.finish(ui, result);
        }
    }

    fn execute_index<S>(&mut self, ui: &mut Ui<'_, Context, S>, index: usize) {
        let target = {
            let state = self.state.lock().unwrap();

            find_entry(&state.matches, index)
        };

        if let Some((plugin, entry)) = target {
            let result = plugin.lock().unwrap().execute_entry(entry);

            self.finish(ui, result);
        }
    }

    fn combo<S>(&mut self, ui: &mut Ui<'_, Context, S>, key: char) {
        if let Some((plugin, entry)) = self.selected_entry() {
            let result = plugin
                .lock()
                .unwrap()
                .handle_entry_with_combo_key(entry, ComboKey::Ctrl(key));

            self.finish(ui, result);
        }
    }

    fn finish<S>(&mut self, ui: &mut Ui<'_, Context, S>, result: ExecuteResult) {
        match result {
            ExecuteResult::Exit => ui.context_mut().quit = true,
            ExecuteResult::Refresh => {
                _ = self.sender.send(Message::Refresh);
            }
            ExecuteResult::RefreshWith(text) => {
                self.input.set_value(&text);
                self.input.move_to(text.len(), false);

                _ = self.sender.send(Message::Input(text));
            }
            ExecuteResult::None => {}
        }
    }

    fn apply_action<S>(&mut self, ui: &mut Ui<'_, Context, S>, action: Option<Action>) {
        match action {
            Some(Action::MoveUp) => self.move_selection(-1),
            Some(Action::MoveDown) => self.move_selection(1),
            Some(Action::ExecuteIndex(index)) => self.execute_index(ui, index),
            Some(Action::Combo(key)) => self.combo(ui, key),
            Some(Action::Quit) => ui.context_mut().quit = true,
            None => {}
        }
    }
}

fn plugin<P: Plugin + 'static>(plugin: P) -> Arc<Mutex<dyn Plugin>> {
    Arc::new(Mutex::new(plugin))
}

fn run_matcher(
    state: Arc<Mutex<State>>,
    receiver: Receiver<Message>,
    plugins: Vec<Arc<Mutex<dyn Plugin>>>,
    proxy: blit_desktop::EventLoopProxy<()>,
) {
    std::thread::Builder::new()
        .name("launcher-matcher".to_string())
        .spawn(move || {
            let mut last_query = String::new();

            while let Ok(message) = receiver.recv() {
                match message {
                    Message::Input(query) => {
                        last_query = query;

                        compute(&state, &plugins, &last_query);
                    }
                    Message::Refresh => {
                        for plugin in &plugins {
                            plugin.lock().unwrap().refresh();
                        }

                        compute(&state, &plugins, &last_query);
                    }
                }

                _ = proxy.send_event(());
            }
        })
        .unwrap();
}

fn run_icon_worker(
    data: Arc<Mutex<HashMap<IconKey, ImageData>>>,
    receiver: Receiver<IconKey>,
    proxy: blit_desktop::EventLoopProxy<()>,
) {
    std::thread::Builder::new()
        .name("launcher-icons".to_string())
        .spawn(move || {
            while let Ok(first) = receiver.recv() {
                let mut batch = vec![first];

                while let Ok(next) = receiver.try_recv() {
                    batch.push(next);
                }

                let mut seen = HashSet::new();
                batch.retain(|key| seen.insert(key.clone()));

                if batch.len() == 1 {
                    let key = &batch[0];

                    if let Some(image) = crate::icons::decode(&key.icon, key.size) {
                        data.lock().unwrap().insert(key.clone(), image);
                    }
                } else {
                    let workers = std::thread::available_parallelism()
                        .map(|it| it.get())
                        .unwrap_or(1);
                    let chunk = batch.len().div_ceil(workers).max(1);
                    let decoded = Mutex::new(Vec::new());

                    std::thread::scope(|scope| {
                        for chunk in batch.chunks(chunk) {
                            let decoded = &decoded;

                            scope.spawn(move || {
                                let mut local = Vec::with_capacity(chunk.len());

                                for key in chunk {
                                    if let Some(image) = crate::icons::decode(&key.icon, key.size) {
                                        local.push((key.clone(), image));
                                    }
                                }

                                decoded.lock().unwrap().extend(local);
                            });
                        }
                    });

                    data.lock().unwrap().extend(decoded.into_inner().unwrap());
                }

                _ = proxy.send_event(());
            }
        })
        .unwrap();
}

fn compute(state: &Arc<Mutex<State>>, plugins: &[Arc<Mutex<dyn Plugin>>], query: &str) {
    let mut matches = Vec::new();

    if !query.trim().is_empty() {
        for plugin in plugins {
            for m in plugin.lock().unwrap().get_matches(query) {
                matches.push((plugin.clone(), m));
            }
        }

        matches.sort_by(|a, b| a.1.group_name.cmp(&b.1.group_name));
        matches.sort_by(|a, b| match (&a.1.score, &b.1.score) {
            (MatchScore::Exact, MatchScore::Exact) => std::cmp::Ordering::Equal,
            (MatchScore::Exact, _) => std::cmp::Ordering::Less,
            (_, MatchScore::Exact) => std::cmp::Ordering::Greater,
            (MatchScore::Number(sa), MatchScore::Number(sb)) => sb.cmp(sa),
        });
    }

    let total = matches
        .iter()
        .map(|(_, m)| match &m.result {
            MatchResult::Single(_) => 1,
            MatchResult::Multiple(entries) => entries.len(),
        })
        .sum();

    let rows = visual_rows(&matches);

    let mut state = state.lock().unwrap();

    state.matches = matches;
    state.rows = Arc::new(rows);
    state.total_matches = total;
    state.generation += 1;

    if state.selected >= total {
        state.selected = total.saturating_sub(1);
    }
}

fn row_height(row: &VisualRow) -> f32 {
    match row {
        VisualRow::Group(_) => 32.0,
        VisualRow::Entry { .. } => 40.0,
    }
}

fn visual_rows(matches: &[(Arc<Mutex<dyn Plugin>>, Match)]) -> Vec<VisualRow> {
    let mut rows = Vec::new();
    let mut flat = 0;

    for (plugin, m) in matches {
        rows.push(VisualRow::Group(m.group_name.clone()));

        match &m.result {
            MatchResult::Single(entry) => {
                rows.push(VisualRow::Entry {
                    plugin: plugin.clone(),
                    entry: *entry,
                    flat,
                });

                flat += 1;
            }
            MatchResult::Multiple(entries) => {
                for entry in entries {
                    rows.push(VisualRow::Entry {
                        plugin: plugin.clone(),
                        entry: *entry,
                        flat,
                    });

                    flat += 1;
                }
            }
        }
    }

    rows
}

fn find_entry(
    matches: &[(Arc<Mutex<dyn Plugin>>, Match)],
    index: usize,
) -> Option<(Arc<Mutex<dyn Plugin>>, Entry)> {
    let mut i = 0;

    for (plugin, m) in matches {
        match &m.result {
            MatchResult::Single(entry) => {
                if i == index {
                    return Some((plugin.clone(), *entry));
                }

                i += 1;
            }
            MatchResult::Multiple(entries) => {
                for entry in entries {
                    if i == index {
                        return Some((plugin.clone(), *entry));
                    }

                    i += 1;
                }
            }
        }
    }

    None
}

fn launcher_keymap(event: KeyboardEvent<'_>, multiline: bool) -> Option<Edit> {
    match event {
        KeyboardEvent::Key(key) => {
            if key.modifiers.control()
                && let Key::Character(c) = key.key
                && matches!(c, 'f' | 'd' | '0'..='9')
            {
                return None;
            }

            match key.key {
                Key::ArrowUp | Key::ArrowDown | Key::Tab | Key::Escape => None,
                _ => default_keymap(KeyboardEvent::Key(key), multiline),
            }
        }
        KeyboardEvent::Text(text) => default_keymap(KeyboardEvent::Text(text), multiline),
    }
}

fn handle_key(event: KeyboardEvent<'_>) -> Option<Action> {
    let KeyboardEvent::Key(key) = event else {
        return None;
    };

    if !key.pressed {
        return None;
    }

    if key.modifiers.control() {
        if let Key::Character(c) = key.key {
            return match c {
                'f' => Some(Action::Combo('f')),
                'd' => Some(Action::Combo('d')),
                '1'..='9' => Some(Action::ExecuteIndex(c as usize - '1' as usize)),
                '0' => Some(Action::ExecuteIndex(9)),
                _ => None,
            };
        }

        return None;
    }

    match key.key {
        Key::ArrowUp => Some(Action::MoveUp),
        Key::Tab if key.modifiers.shift() => Some(Action::MoveUp),
        Key::ArrowDown | Key::Tab => Some(Action::MoveDown),
        Key::Escape => Some(Action::Quit),
        _ => None,
    }
}

fn build_group(ui: Ui<'_, Context>, name: &str) {
    let mut ui = ui
        .constrain(Constraints {
            min: Size::new(0.0, 32.0),
            max: Size::new(f32::INFINITY, 32.0),
        })
        .layout(flex::row().align(Align::End))
        .pad(Sides {
            top: 8.0,
            right: 8.0,
            bottom: 4.0,
            left: 16.0,
        });

    ui.child().insert(
        Text::new(name).style(
            TextStyle::new()
                .size(12.0)
                .weight(600)
                .color(SETTINGS.colors.outline),
        ),
    );
}

fn layer_scale<S>(ui: &mut Ui<'_, Context, S>) -> u32 {
    ui.context_mut()
        .layer()
        .map(|layer| layer.scale().ceil().max(1.0) as u32)
        .unwrap_or(1)
}

fn build_entry(
    ui: Ui<'_, Context>,
    row: &Row,
    flat: usize,
    selected: bool,
    icons: &mut IconStore,
    scale: u32,
) -> Option<usize> {
    let mut ui = ui
        .constrain(Constraints {
            min: Size::new(0.0, 40.0),
            max: Size::new(f32::INFINITY, 40.0),
        })
        .layout(flex::row().align(Align::Center))
        .pad(Sides::x(8.0));

    let icon_size = 20 * scale;

    let press = ui.interact(interact::press());

    // the background is inset 8 from the row; 8 of padding here plus 8 outside
    // keeps the content at 16
    let mut content = ui
        .child()
        .item(flex::item().grow())
        .layout(
            flex::row()
                .align(Align::Center)
                .justify(Justify::SpaceBetween),
        )
        .pad(Sides::x(8.0));

    let background_alpha = if selected {
        Some(38)
    } else if press.hovered {
        Some(19)
    } else {
        None
    };

    if let Some(alpha) = background_alpha {
        content.insert(
            Rectangle::new()
                .background(Fill::Solid(SETTINGS.colors.foreground.with_alpha(alpha)))
                .radius(BorderRadius::all(4.0)),
        );
    }

    {
        let mut left = content
            .child()
            .item(flex::item().grow())
            .layout(flex::row().align(Align::Center).gap(8.0))
            .pad(Sides::new().right(8.0));

        if row.icon.is_some() || row.icon_placeholder {
            let mut slot = left.child().item(flex::item().width(20.0).height(20.0));

            let handle = row
                .icon
                .as_ref()
                .and_then(|icon| icon_handle(&mut slot, icons, icon, icon_size));

            match handle {
                Some(handle) => {
                    slot.insert(Image::new(handle).fit(ImageFit::Contain));
                }
                None => {
                    let mut slot =
                        slot.layout(flex::row().align(Align::Center).justify(Justify::Center));

                    slot.child()
                        .item(flex::item().width(10.0).height(10.0))
                        .insert(
                            Rectangle::new()
                                .background(Fill::Solid(SETTINGS.colors.foreground.with_alpha(97)))
                                .radius(BorderRadius::all(5.0)),
                        );
                }
            }
        }

        left.child().item(flex::item().grow()).insert(
            Text::new(&row.label)
                .style(
                    TextStyle::new()
                        .font(FontId(if row.monospace { 1 } else { 0 }))
                        .size(14.0)
                        .color(SETTINGS.colors.foreground),
                )
                .options(
                    TextOptions::new()
                        .max_lines(1)
                        .overflow(TextOverflow::Ellipsis)
                        .vertical_align(VerticalAlign::Center),
                ),
        );
    }

    // always reserve the hint space so the label width limit does not depend on it
    let visible = flat < 10;
    let number = if flat == 9 { 0 } else { flat + 1 };

    let mut hint = content
        .child()
        .item(flex::item())
        .layout(flex::row().align(Align::Center).justify(Justify::Center))
        .pad(Sides::xy(6.0, 2.0));

    hint.insert(
        Rectangle::new()
            .border(Border::solid(
                1.0,
                if visible {
                    SETTINGS.colors.foreground.with_alpha(48)
                } else {
                    Color::TRANSPARENT
                },
            ))
            .radius(BorderRadius::all(4.0)),
    );

    let label = format!("Ctrl + {number}");

    hint.child().insert(
        Text::new(&label).style(TextStyle::new().size(11.0).color(if visible {
            SETTINGS.colors.foreground
        } else {
            Color::TRANSPARENT
        })),
    );

    press.clicked.then_some(flat)
}

fn icon_handle(
    ui: &mut Ui<'_, Context>,
    icons: &mut IconStore,
    icon: &Arc<Icon>,
    icon_size: u32,
) -> Option<ImageHandle> {
    let key = IconKey {
        icon: icon.clone(),
        size: icon_size,
    };

    if let Some(handle) = icons.handles.get(&key) {
        return Some(handle.clone());
    }

    if icons.requested.insert(key.clone()) {
        _ = icons.sender.send(key.clone());
    }

    let data = icons.data.lock().unwrap().remove(&key)?;

    let handle = match ui.context_mut().create_image(data) {
        Ok(handle) => handle,
        Err(_) => {
            icons.requested.remove(&key);

            return None;
        }
    };

    icons.handles.insert(key, handle.clone());

    Some(handle)
}
