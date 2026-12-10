use std::{collections::HashMap, time::Duration};

use blit::Ui;
use zbus::{Connection, OwnedObjectPath, OwnedVariant, Proxy};

use crate::state::{BluetoothState, STATE};

use super::status_icon;

type Context = blit_desktop::DesktopContext<blit_desktop::wgpu::Backend>;

type ManagedObjects = HashMap<OwnedObjectPath, HashMap<String, HashMap<String, OwnedVariant>>>;

pub fn build_widget(ui: Ui<'_, Context>, state: &BluetoothState) {
    status_icon(ui, state.label, state.active);
}

#[derive(Clone, Copy, PartialEq)]
enum BluetoothStatus {
    Off,
    Idle,
    Connected,
    Discovering,
}

pub fn run_background_thread() {
    std::thread::Builder::new()
        .name("bluetooth".to_string())
        .spawn(move || {
            let delay = Duration::from_secs(1);

            let mut connection = None;
            let mut previous: Option<BluetoothStatus> = None;

            loop {
                let result = smol::block_on(query(&mut connection)).unwrap_or(BluetoothStatus::Off);

                if previous != Some(result) {
                    let label = match result {
                        BluetoothStatus::Off => "󰂲",
                        BluetoothStatus::Idle => "󰂯",
                        BluetoothStatus::Connected => "󰂱",
                        BluetoothStatus::Discovering => "󰂳",
                    };

                    {
                        let mut state = STATE.lock().unwrap();

                        state.bluetooth = BluetoothState {
                            label,
                            active: result != BluetoothStatus::Off,
                        };
                    }

                    previous = Some(result);

                    crate::refresh::broadcast();
                }

                std::thread::sleep(delay);
            }
        })
        .unwrap();
}

/// reads BlueZ's object tree over the system bus; the connection is dropped on failure so the next poll reconnects
async fn query(connection: &mut Option<Connection>) -> Option<BluetoothStatus> {
    if connection.is_none() {
        *connection = Connection::system().await.ok();
    }

    let objects = managed_objects(connection.as_ref()?).await;

    if objects.is_err() {
        *connection = None;
    }

    Some(status(&objects.ok()?))
}

async fn managed_objects(connection: &Connection) -> zbus::Result<ManagedObjects> {
    Proxy::new(
        connection,
        "org.bluez",
        "/",
        "org.freedesktop.DBus.ObjectManager",
    )
    .await?
    .call("GetManagedObjects", &())
    .await
}

fn status(objects: &ManagedObjects) -> BluetoothStatus {
    let mut powered = false;
    let mut discovering = false;
    let mut connected = false;

    for interfaces in objects.values() {
        if let Some(adapter) = interfaces.get("org.bluez.Adapter1") {
            powered |= flag(adapter, "Powered");
            discovering |= flag(adapter, "Discovering");
        }

        if let Some(device) = interfaces.get("org.bluez.Device1") {
            connected |= flag(device, "Connected");
        }
    }

    if !powered {
        BluetoothStatus::Off
    } else if connected {
        BluetoothStatus::Connected
    } else if discovering {
        BluetoothStatus::Discovering
    } else {
        BluetoothStatus::Idle
    }
}

fn flag(properties: &HashMap<String, OwnedVariant>, name: &str) -> bool {
    properties
        .get(name)
        .and_then(|value| value.downcast_ref::<bool>().ok())
        .unwrap_or(false)
}
