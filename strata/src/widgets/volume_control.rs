use std::{
    collections::HashMap,
    process::Stdio,
    sync::{
        Arc, Mutex,
        mpsc::{self, Receiver, Sender},
    },
    time::{Duration, Instant},
};

use blit::{Container, Sides, Ui};
use blit_gui::{
    color::Color,
    image::{Image, ImageData, ImageFit, ImageHandle},
    rectangle::Rectangle,
    shadow::Shadow,
    style::{Border, BorderRadius, Fill},
    text::{FontId, HorizontalAlign, Text, TextOptions, TextOverflow, TextStyle, VerticalAlign},
};
use blit_widget::{
    interact,
    layout::{Align, Justify, flex},
    popover::{Popover, PopoverState},
};
use common::{cmd, settings::ColorExt as _};
use serde::Deserialize;

use crate::settings::SETTINGS;

type Context = blit_desktop::DesktopContext<blit_desktop::wgpu::Backend>;

pub const PANEL_WIDTH: f32 = 340.0;
/// logical size of app icons; decode and theme lookup must use this same size
/// or the raster is scaled to the slot and looks pixelated
const APP_ICON_SIZE: u32 = 24;

#[derive(Clone, Debug)]
pub enum SoundAction {
    ToggleMute { ids: Vec<u32>, muted: bool },
    SetVolume { ids: Vec<u32>, percent: u8 },
    SetDefault(u32),
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Device {
    pub id: u32,
    pub name: String,
    pub volume: f32,
    pub muted: bool,
    pub is_default: bool,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Stream {
    pub ids: Vec<u32>,
    pub name: String,
    pub binary: Option<String>,
    pub icon_name: Option<String>,
    pub app_name: Option<String>,
    pub icon: Option<String>,
    pub volume: f32,
    pub muted: bool,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct SoundSnapshot {
    pub sinks: Vec<Device>,
    pub sources: Vec<Device>,
    pub streams: Vec<Stream>,
}

impl SoundSnapshot {
    pub fn default_sink(&self) -> Option<&Device> {
        self.sinks
            .iter()
            .find(|device| device.is_default)
            .or_else(|| self.sinks.first())
    }

    pub fn default_source(&self) -> Option<&Device> {
        self.sources
            .iter()
            .find(|device| device.is_default)
            .or_else(|| self.sources.first())
    }
}

pub fn start(
    proxy: blit_desktop::EventLoopProxy<()>,
    receiver: Receiver<SoundAction>,
) -> Arc<Mutex<Arc<SoundSnapshot>>> {
    let snapshot = Arc::new(Mutex::new(Arc::new(SoundSnapshot::default())));
    let thread_snapshot = snapshot.clone();

    std::thread::Builder::new()
        .name("strata-sound".to_string())
        .spawn(move || {
            let delay = Duration::from_millis(250);
            let mut last_sent: HashMap<u32, u8> = HashMap::new();

            loop {
                let next = poll_snapshot();

                {
                    let mut current = thread_snapshot.lock().unwrap();

                    if **current != next {
                        last_sent.retain(|id, percent| {
                            let volume = next
                                .sinks
                                .iter()
                                .chain(next.sources.iter())
                                .find(|device| device.id == *id)
                                .map(|device| device.volume)
                                .or_else(|| {
                                    next.streams
                                        .iter()
                                        .find(|stream| stream.ids.contains(id))
                                        .map(|stream| stream.volume)
                                });

                            volume.map(|volume| (volume * 100.).round().clamp(0., 100.) as u8)
                                == Some(*percent)
                        });
                        *current = Arc::new(next);
                        _ = proxy.send_event(());
                    }
                }

                match receiver.recv_timeout(delay) {
                    Ok(action) => {
                        handle_action(action, &mut last_sent);

                        while let Ok(action) = receiver.try_recv() {
                            handle_action(action, &mut last_sent);
                        }
                    }
                    Err(mpsc::RecvTimeoutError::Timeout) => {}
                    Err(mpsc::RecvTimeoutError::Disconnected) => break,
                }
            }
        })
        .unwrap();

    snapshot
}

fn handle_action(action: SoundAction, last_sent: &mut HashMap<u32, u8>) {
    match action {
        SoundAction::ToggleMute { .. } | SoundAction::SetDefault(_) => dispatch(action),
        SoundAction::SetVolume { ids, percent } => {
            let due: Vec<u32> = ids
                .iter()
                .copied()
                .filter(|id| last_sent.get(id) != Some(&percent))
                .collect();

            if !due.is_empty() {
                dispatch(SoundAction::SetVolume {
                    ids: due.clone(),
                    percent,
                });

                for id in due {
                    last_sent.insert(id, percent);
                }
            }
        }
    }
}

fn wpctl(args: &[&str]) {
    _ = std::process::Command::new("wpctl")
        .args(args)
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status();
}

fn dispatch(action: SoundAction) {
    match action {
        SoundAction::ToggleMute { ids, muted } => {
            for id in ids {
                wpctl(&["set-mute", &id.to_string(), if muted { "1" } else { "0" }]);
            }
        }
        SoundAction::SetDefault(id) => {
            wpctl(&["set-default", &id.to_string()]);
        }
        SoundAction::SetVolume { ids, percent } => {
            for id in ids {
                wpctl(&["set-volume", &id.to_string(), &format!("{percent}%")]);
            }
        }
    }
}

#[derive(Deserialize)]
struct DumpObject {
    id: u32,
    #[serde(rename = "type")]
    ty: String,
    info: Option<DumpInfo>,
    props: Option<HashMap<String, serde_json::Value>>,
    metadata: Option<Vec<MetaEntry>>,
}

#[derive(Deserialize)]
struct DumpInfo {
    props: Option<HashMap<String, serde_json::Value>>,
    params: Option<DumpParams>,
}

#[derive(Deserialize)]
struct DumpParams {
    #[serde(rename = "Props", default)]
    props: Vec<NodeProps>,
    #[serde(rename = "Route", default)]
    routes: Vec<DeviceRoute>,
}

#[derive(Deserialize)]
struct NodeProps {
    #[serde(rename = "channelVolumes", default)]
    channel_volumes: Vec<f32>,
    #[serde(default)]
    mute: bool,
}

impl NodeProps {
    /// wpctl reports the cube root of the linear channel volume
    fn volume(&self) -> (f32, bool) {
        let count = self.channel_volumes.len();
        let mean = if count == 0 {
            0.0
        } else {
            self.channel_volumes.iter().sum::<f32>() / count as f32
        };

        (mean.cbrt(), self.mute)
    }
}

#[derive(Deserialize)]
struct DeviceRoute {
    device: Option<u64>,
    #[serde(default)]
    props: RouteProps,
}

#[derive(Deserialize, Default)]
struct RouteProps {
    #[serde(default)]
    mute: bool,
}

fn hardware_muted(
    props: &HashMap<String, serde_json::Value>,
    hardware_mutes: &HashMap<u64, HashMap<u64, bool>>,
) -> bool {
    let device = props.get("device.id").and_then(|value| value.as_u64());
    let route = props
        .get("card.profile.device")
        .and_then(|value| value.as_u64());

    match (device, route) {
        (Some(device), Some(route)) => hardware_mutes
            .get(&device)
            .and_then(|routes| routes.get(&route))
            .copied()
            .unwrap_or(false),
        _ => false,
    }
}

fn node_volume(object: &DumpObject) -> (f32, bool) {
    object
        .info
        .as_ref()
        .and_then(|info| info.params.as_ref())
        .and_then(|params| params.props.first())
        .map(NodeProps::volume)
        .unwrap_or((0.0, false))
}

#[derive(Deserialize)]
struct MetaEntry {
    key: String,
    // values are heterogeneous across metadata objects (ints, strings,
    // bools, or objects like {"name": ...} for the default-device entries)
    value: Option<serde_json::Value>,
}

fn str_prop<'a>(props: &'a HashMap<String, serde_json::Value>, key: &str) -> Option<&'a str> {
    props.get(key).and_then(|value| value.as_str())
}

fn poll_snapshot() -> SoundSnapshot {
    let Ok(output) = cmd!("pw-dump").stderr(Stdio::null()).output() else {
        return SoundSnapshot::default();
    };
    let Ok(objects) = serde_json::from_slice::<Vec<DumpObject>>(&output.stdout) else {
        return SoundSnapshot::default();
    };

    let mut default_sink: Option<String> = None;
    let mut default_source: Option<String> = None;
    let mut clients: HashMap<u64, &HashMap<String, serde_json::Value>> = HashMap::new();
    let mut hardware_mutes: HashMap<u64, HashMap<u64, bool>> = HashMap::new();

    for object in &objects {
        match object.ty.as_str() {
            "PipeWire:Interface:Metadata" => {
                let is_default = object
                    .props
                    .as_ref()
                    .and_then(|props| str_prop(props, "metadata.name"))
                    == Some("default");

                if !is_default {
                    continue;
                }

                if let Some(entries) = &object.metadata {
                    for entry in entries {
                        match entry.key.as_str() {
                            "default.audio.sink" => {
                                default_sink = entry
                                    .value
                                    .as_ref()
                                    .and_then(|value| value.get("name"))
                                    .and_then(|name| name.as_str())
                                    .map(str::to_string);
                            }
                            "default.audio.source" => {
                                default_source = entry
                                    .value
                                    .as_ref()
                                    .and_then(|value| value.get("name"))
                                    .and_then(|name| name.as_str())
                                    .map(str::to_string);
                            }
                            _ => {}
                        }
                    }
                }
            }
            "PipeWire:Interface:Device" => {
                let routes = object
                    .info
                    .as_ref()
                    .and_then(|info| info.params.as_ref())
                    .map(|params| &params.routes);

                if let Some(routes) = routes {
                    hardware_mutes.insert(
                        object.id as u64,
                        routes
                            .iter()
                            .filter_map(|route| Some((route.device?, route.props.mute)))
                            .collect(),
                    );
                }
            }
            "PipeWire:Interface:Client" => {
                if let Some(props) = object.info.as_ref().and_then(|info| info.props.as_ref()) {
                    clients.insert(object.id as u64, props);
                }
            }
            _ => {}
        }
    }

    let mut snapshot = SoundSnapshot::default();

    for object in &objects {
        if object.ty != "PipeWire:Interface:Node" {
            continue;
        }
        let Some(props) = object.info.as_ref().and_then(|info| info.props.as_ref()) else {
            continue;
        };
        let Some(media_class) = str_prop(props, "media.class") else {
            continue;
        };

        match media_class {
            "Audio/Sink" | "Audio/Source" => {
                let node_name = str_prop(props, "node.name").unwrap_or_default();
                let is_default = if media_class == "Audio/Sink" {
                    default_sink.as_deref() == Some(node_name)
                } else {
                    default_source.as_deref() == Some(node_name)
                };
                let (volume, node_muted) = node_volume(object);
                let muted = node_muted
                    || (media_class == "Audio/Source" && hardware_muted(props, &hardware_mutes));

                let device = Device {
                    id: object.id,
                    name: str_prop(props, "node.description")
                        .or_else(|| str_prop(props, "node.nick"))
                        .unwrap_or(node_name)
                        .to_string(),
                    volume,
                    muted,
                    is_default,
                };

                if media_class == "Audio/Sink" {
                    snapshot.sinks.push(device);
                } else {
                    snapshot.sources.push(device);
                }
            }
            _ if media_class.starts_with("Stream/Output") => {
                let client_props = props
                    .get("client.id")
                    .and_then(|value| value.as_u64())
                    .and_then(|client_id| clients.get(&client_id).copied());

                let binary = client_props
                    .and_then(|client| str_prop(client, "application.process.binary"))
                    .map(str::to_string);

                let icon_name = str_prop(props, "application.icon-name")
                    .or_else(|| {
                        client_props.and_then(|client| str_prop(client, "application.icon-name"))
                    })
                    .map(str::to_string);
                let app_name = str_prop(props, "application.name").map(str::to_string);
                let icon = icon_name.clone().or_else(|| binary.clone());

                let (volume, muted) = node_volume(object);

                snapshot.streams.push(Stream {
                    ids: vec![object.id],
                    name: app_name
                        .as_deref()
                        .or_else(|| str_prop(props, "media.name"))
                        .or_else(|| str_prop(props, "node.description"))
                        .unwrap_or_default()
                        .to_string(),
                    binary,
                    icon_name,
                    app_name,
                    icon,
                    volume,
                    muted,
                });
            }
            _ => {}
        }
    }

    let raw_streams = std::mem::take(&mut snapshot.streams);
    let mut merged: Vec<Stream> = Vec::new();

    for stream in raw_streams {
        if let Some(existing) = merged
            .iter_mut()
            .find(|existing| existing.name == stream.name && existing.binary == stream.binary)
        {
            let count = existing.ids.len() as f32;
            existing.volume = (existing.volume * count + stream.volume) / (count + 1.);
            existing.muted = existing.muted && stream.muted;

            if existing.icon.is_none() {
                existing.icon = stream.icon;
            }

            if existing.icon_name.is_none() {
                existing.icon_name = stream.icon_name;
            }

            if existing.app_name.is_none() {
                existing.app_name = stream.app_name;
            }

            existing.ids.extend(stream.ids);
        } else {
            merged.push(stream);
        }
    }

    snapshot.streams = merged;
    snapshot.streams.sort_by(|a, b| a.name.cmp(&b.name));

    snapshot
}

fn label(text: &str) -> Text<'_> {
    Text::new(text)
        .style(
            TextStyle::new()
                .font(FontId(1))
                .size(14.0)
                .weight(600)
                .color(SETTINGS.colors.foreground),
        )
        .options(
            TextOptions::new()
                .max_lines(1)
                .overflow(TextOverflow::Ellipsis)
                .vertical_align(VerticalAlign::Center),
        )
}

pub fn build_widget(
    mut ui: Ui<'_, Context>,
    snapshot: &SoundSnapshot,
    icons: &mut HashMap<String, Option<ImageHandle>>,
    input_picker: &mut PopoverState,
    output_picker: &mut PopoverState,
    optimistic: &mut HashMap<u32, (f32, Instant)>,
    sound_actions: &Sender<SoundAction>,
) {
    let scale = ui
        .context_mut()
        .layer()
        .map(|layer| layer.scale().ceil().max(1.0) as u32)
        .unwrap_or(1);
    let mut container = ui.layout(flex::column().align(Align::Stretch)).pad(Sides {
        left: 8.,
        top: 8.,
        right: 8.,
        bottom: 16.,
    });

    // claim presses on the panel that the mute icons and volume bars do not,
    // so only clicks on the bare background reach the root quit handler
    let _panel_press = container.interact(interact::press());

    container.insert(
        Rectangle::new()
            .background(Fill::Solid(SETTINGS.colors.background))
            .border(Border::solid(
                1.0,
                SETTINGS.colors.foreground.with_alpha(26),
            ))
            .radius(BorderRadius::all(8.)),
    );

    if let Some(device) = snapshot.default_source() {
        device_section(
            &mut container,
            device,
            if device.muted { "󰍭" } else { "󰍬" },
            input_picker,
            &snapshot.sources,
            optimistic,
            sound_actions,
        );
    }

    if let Some(device) = snapshot.default_sink() {
        device_section(
            &mut container,
            device,
            volume_icon(device.volume, device.muted),
            output_picker,
            &snapshot.sinks,
            optimistic,
            sound_actions,
        );
    }

    if (!snapshot.sinks.is_empty() || !snapshot.sources.is_empty()) && !snapshot.streams.is_empty()
    {
        container
            .child()
            .item(flex::item().height(8.))
            .insert(Rectangle::new().background(Fill::Solid(Color::TRANSPARENT)));
        container.child().item(flex::item().height(1.)).insert(
            Rectangle::new().background(Fill::Solid(SETTINGS.colors.foreground.with_alpha(26))),
        );
    }

    if !snapshot.streams.is_empty() {
        let mut streams = container
            .child()
            .ui()
            .layout(flex::column().align(Align::Stretch).gap(16.))
            .pad(Sides::new().top(8.));

        for stream in &snapshot.streams {
            stream_section(
                &mut streams,
                stream,
                icons,
                scale,
                optimistic,
                sound_actions,
            );
        }
    }
}

fn hover_bg<L: blit::Layout<Context>>(container: &mut Container<'_, Context, L>, active: bool) {
    let alpha = if active { 26 } else { 13 };

    container.insert(
        Rectangle::new()
            .background(Fill::Solid(SETTINGS.colors.foreground.with_alpha(alpha)))
            .radius(BorderRadius::all(4.)),
    );
}

fn device_section<L: blit::Layout<Context>>(
    container: &mut Container<'_, Context, L>,
    device: &Device,
    icon: &str,
    picker: &mut PopoverState,
    devices: &[Device],
    optimistic: &mut HashMap<u32, (f32, Instant)>,
    sound_actions: &Sender<SoundAction>,
) {
    let mut section = container
        .child()
        .ui()
        .layout(flex::column().align(Align::Stretch).gap(4.));

    if devices.len() <= 1 {
        let mut header = section
            .child()
            .ui()
            .layout(flex::row().align(Align::Center).gap(8.))
            .pad(Sides::all(8.));

        header.child().insert(label(&device.name));
    } else {
        let mut chosen: Option<u32> = None;

        {
            let mut header = section
                .child()
                .ui()
                .layout(flex::row().align(Align::Center).gap(8.))
                .pad(Sides::all(8.));

            // clicks on the name are claimed by the popover trigger first;
            // this handles clicks elsewhere in the row (e.g. on the icon)
            let press = header.interact(interact::press());

            if press.activated {
                picker.open = !picker.open;
            }

            if press.hovered {
                hover_bg(&mut header, press.active);
            }

            // popup spans the panel's inner width (panel width minus its 8-unit
            // padding on both sides), centered on the panel: the trigger starts
            // a further 8 units right (header padding), hence the -8 x offset
            Popover::new(picker)
                .width(PANEL_WIDTH - 16.)
                .x(-8.)
                .y(6.)
                .begin(header.child().item(flex::item().grow()).ui())
                .trigger(|mut ui, _press, _open| {
                    ui.insert(label(&device.name));
                })
                .content(|ui| {
                    let mut list = ui
                        .layout(flex::column().align(Align::Stretch).gap(4.))
                        .pad(Sides::all(8.));

                    for shadow in [
                        Shadow::new(Color::rgba(0, 0, 0, 51))
                            .radius(BorderRadius::all(8.))
                            .offset(blit::LogicalPoint::new(0., 3.))
                            .blur(3.)
                            .spread(-2.),
                        Shadow::new(Color::rgba(0, 0, 0, 36))
                            .radius(BorderRadius::all(8.))
                            .offset(blit::LogicalPoint::new(0., 3.))
                            .blur(4.),
                        Shadow::new(Color::rgba(0, 0, 0, 31))
                            .radius(BorderRadius::all(8.))
                            .offset(blit::LogicalPoint::new(0., 1.))
                            .blur(8.),
                    ] {
                        list.insert(shadow);
                    }

                    list.insert(
                        Rectangle::new()
                            .background(Fill::Solid(SETTINGS.colors.background))
                            .border(Border::solid(
                                1.0,
                                SETTINGS.colors.foreground.with_alpha(26),
                            ))
                            .radius(BorderRadius::all(8.)),
                    );

                    for option in devices {
                        let mut row = list
                            .child()
                            .ui()
                            .layout(flex::row().align(Align::Center).gap(8.))
                            .pad(Sides::all(8.));

                        let press = row.interact(interact::press());

                        if press.hovered {
                            hover_bg(&mut row, press.active);
                        }

                        row.child().insert(label(&option.name));

                        if press.clicked {
                            chosen = Some(option.id);
                        }
                    }
                });

            header.child().insert(
                Text::new("󰅀").style(
                    TextStyle::new()
                        .size(16.0)
                        .color(SETTINGS.colors.foreground),
                ),
            );

            if let Some(id) = chosen {
                picker.open = false;
                _ = sound_actions.send(SoundAction::SetDefault(id));
            }
        }
    }

    volume_row(
        section.child().ui(),
        &[device.id],
        icon,
        device.volume,
        device.muted,
        optimistic,
        sound_actions,
    );
}

fn stream_section<L: blit::Layout<Context>>(
    container: &mut Container<'_, Context, L>,
    stream: &Stream,
    icons: &mut HashMap<String, Option<ImageHandle>>,
    scale: u32,
    optimistic: &mut HashMap<u32, (f32, Instant)>,
    sound_actions: &Sender<SoundAction>,
) {
    let mut section = container
        .child()
        .ui()
        .layout(flex::column().align(Align::Stretch).gap(4.));

    {
        let mut row = section
            .child()
            .ui()
            .layout(flex::row().align(Align::Center).gap(8.))
            .pad(Sides {
                top: 8.,
                right: 8.,
                bottom: 0.,
                left: 0.,
            });

        {
            let mut slot = row
                .child()
                .item(flex::item().width(40.).height(APP_ICON_SIZE as f32))
                .ui();

            match icon_handle(&mut slot, icons, stream, scale) {
                Some(handle) => {
                    let mut slot =
                        slot.layout(flex::row().align(Align::Center).justify(Justify::Center));

                    slot.child()
                        .item(
                            flex::item()
                                .width(APP_ICON_SIZE as f32)
                                .height(APP_ICON_SIZE as f32),
                        )
                        .insert(Image::new(handle).fit(ImageFit::Contain));
                }
                None => {
                    let mut slot =
                        slot.layout(flex::row().align(Align::Center).justify(Justify::Center));

                    slot.child()
                        .item(
                            flex::item()
                                .width(APP_ICON_SIZE as f32)
                                .height(APP_ICON_SIZE as f32),
                        )
                        .insert(
                            Rectangle::new()
                                .background(Fill::Solid(SETTINGS.colors.foreground.with_alpha(47)))
                                .radius(BorderRadius::all(12.)),
                        );
                }
            }
        }

        row.child()
            .item(flex::item().grow())
            .insert(label(&stream.name));
    }

    volume_row(
        section.child().ui(),
        &stream.ids,
        volume_icon(stream.volume, stream.muted),
        stream.volume,
        stream.muted,
        optimistic,
        sound_actions,
    );
}

fn volume_row(
    ui: Ui<'_, Context>,
    ids: &[u32],
    icon: &str,
    volume: f32,
    muted: bool,
    optimistic: &mut HashMap<u32, (f32, Instant)>,
    sound_actions: &Sender<SoundAction>,
) {
    let mut row = ui
        .layout(flex::row().align(Align::Center).gap(8.))
        .pad(Sides::new().right(8.));

    let icon_clicked = {
        let mut container = row
            .child()
            .item(flex::item().width(40.).height(40.))
            .ui()
            .layout(flex::row().align(Align::Center).justify(Justify::Center));

        let press = container.interact(interact::press());

        if press.hovered {
            let alpha = if press.active { 26 } else { 13 };

            container.insert(
                Rectangle::new()
                    .background(Fill::Solid(SETTINGS.colors.foreground.with_alpha(alpha)))
                    .radius(BorderRadius::all(20.)),
            );
        }

        container.child().insert(
            Text::new(icon)
                .style(TextStyle::new().size(16.0).color(if muted {
                    SETTINGS.colors.foreground.with_alpha(97)
                } else {
                    SETTINGS.colors.foreground
                }))
                .options(
                    TextOptions::new()
                        .horizontal_align(HorizontalAlign::Center)
                        .vertical_align(VerticalAlign::Center),
                ),
        );

        press.clicked
    };

    if icon_clicked {
        _ = sound_actions.send(SoundAction::ToggleMute {
            ids: ids.to_vec(),
            muted: !muted,
        });
    }

    if let Some(fraction) = volume_bar(
        row.child().item(flex::item().grow()).ui(),
        ids.first().copied().unwrap_or(0),
        volume,
        muted,
        optimistic,
    ) {
        _ = sound_actions.send(SoundAction::SetVolume {
            ids: ids.to_vec(),
            percent: (fraction * 100.0).round().clamp(0.0, 100.0) as u8,
        });
    }
}
fn volume_bar(
    ui: Ui<'_, Context>,
    id: u32,
    volume: f32,
    muted: bool,
    optimistic: &mut HashMap<u32, (f32, Instant)>,
) -> Option<f32> {
    let mut container = ui.layout(flex::row().align(Align::Center).justify(Justify::Center));

    let press = container.interact(interact::press());
    let area = container.area();

    // the thumb center travels between the bar ends, inset by the 6-unit
    // spacers plus half the thumb width on each side
    let pointer_fraction = press
        .contact
        .and_then(|contact| container.contact_position(contact))
        .and_then(|position| area.map(|area| (position, area)))
        .map(|(position, area)| {
            ((position.x - area.x - 7.) / (area.width - 14.).max(1.)).clamp(0., 1.)
        });

    let percent = match pointer_fraction {
        Some(fraction) => {
            optimistic.insert(id, (fraction, Instant::now()));
            fraction
        }
        None => match optimistic.get(&id).copied() {
            // expire unconfirmed entries so external volume changes take over again
            Some((value, at))
                if (value - volume).abs() >= 0.005 && at.elapsed() < Duration::from_secs(2) =>
            {
                value
            }
            Some(_) => {
                optimistic.remove(&id);
                volume
            }
            None => volume,
        },
    }
    .clamp(0., 1.);

    let accent = if muted {
        SETTINGS.colors.outline.with_alpha(204)
    } else {
        SETTINGS.colors.accent
    };
    let track = SETTINGS.colors.outline.with_alpha(97);

    // accent and track segments split at the thumb, weighted by the volume;
    // omitted at the extremes so no epsilon-width segment shows at 0%/100%
    // (flex also rejects zero weights)
    if percent > 0.0 {
        container
            .child()
            .item(flex::item().grow().weight(percent.max(0.001)).height(4.))
            .insert(
                Rectangle::new()
                    .background(Fill::Solid(accent))
                    .radius(BorderRadius::all(2.)),
            );
    }

    container.child().item(flex::item().width(6.)).ui();

    container
        .child()
        .item(flex::item().width(2.).height(16.))
        .insert(
            Rectangle::new()
                .background(Fill::Solid(accent))
                .radius(BorderRadius::all(4.)),
        );

    container.child().item(flex::item().width(6.)).ui();

    if percent < 1.0 {
        container
            .child()
            .item(
                flex::item()
                    .grow()
                    .weight((1. - percent).max(0.001))
                    .height(4.),
            )
            .insert(
                Rectangle::new()
                    .background(Fill::Solid(track))
                    .radius(BorderRadius::all(2.)),
            );
    }

    pointer_fraction
}
/// a rule's icon may be a file path (with `~` expansion) or a theme icon name
fn cached_image(
    ui: &mut Ui<'_, Context>,
    cache: &mut HashMap<String, Option<ImageHandle>>,
    key: String,
    load: impl FnOnce() -> Option<ImageData>,
) -> Option<ImageHandle> {
    if let Some(handle) = cache.get(&key) {
        return handle.clone();
    }

    let handle = load().map(|data| {
        use blit_desktop::GraphicsBackend as _;
        ui.context_mut().graphics.create_image(data)
    });

    cache.insert(key, handle.clone());

    handle
}

fn icon_handle(
    ui: &mut Ui<'_, Context>,
    cache: &mut HashMap<String, Option<ImageHandle>>,
    stream: &Stream,
    scale: u32,
) -> Option<ImageHandle> {
    let size = APP_ICON_SIZE * scale;

    if let Some(rule) = SETTINGS.icons.iter().find(|rule| {
        rule.matches(
            stream.icon_name.as_deref(),
            stream.app_name.as_deref(),
            stream.binary.as_deref(),
        )
    }) {
        let handle = cached_image(ui, cache, format!("rule:{}@{size}", rule.icon), || {
            let icon = if rule.icon.contains('/') {
                let path = crate::settings::expand_path(&rule.icon);
                common::icons::icon_from_path(&path)
            } else {
                common::icons::find(&rule.icon, APP_ICON_SIZE as usize, scale as usize)
            };

            icon.and_then(|icon| common::icons::decode(&icon, size))
        });

        if handle.is_some() {
            return handle;
        }
    }

    let icon_name = stream.icon.as_deref()?;

    cached_image(ui, cache, format!("{icon_name}@{size}"), || {
        common::icons::find(icon_name, APP_ICON_SIZE as usize, scale as usize)
            .and_then(|icon| common::icons::decode(&icon, size))
    })
}
fn volume_icon(volume: f32, muted: bool) -> &'static str {
    let percent = (volume * 100.0).round() as u32;

    if muted {
        "󰝟"
    } else if percent < 33 {
        "󰕿"
    } else if percent < 66 {
        "󰖀"
    } else {
        "󰕾"
    }
}
