nestify::nest! {
    pub struct State {
        pub workspaces: pub struct WorkspacesState {
            pub workspaces: Vec<
                #[derive(Clone)]
                pub struct Workspace {
                    pub id: u8,
                    pub urgent: Vec<String>,
                }
            >,
            pub active: u8,

        },
        pub battery: pub struct BatteryState {
            pub label: String,
            pub low: bool
        },
        pub time: String,
        pub bluetooth: pub struct BluetoothState {
            pub label: &'static str,
            pub active: bool
        },
        pub wifi: pub struct WifiState {
            pub label: &'static str,
            pub active: bool
        },
        pub volume: pub struct VolumeState {
            pub label: &'static str,
            pub muted: bool
        },
        pub cooling: pub struct CoolingState {
            pub label: &'static str,
            pub dim: bool
        },
        pub mic: pub struct MicState {
            pub label: &'static str,
            pub muted: bool
        },
        pub daemons: Vec<
            pub struct DaemonState {
                pub running: bool
            }
        >,
    }
}

pub static STATE: std::sync::LazyLock<std::sync::Arc<std::sync::Mutex<State>>> =
    std::sync::LazyLock::new(|| {
        std::sync::Arc::new(std::sync::Mutex::new(State {
            workspaces: WorkspacesState {
                workspaces: Vec::new(),
                active: 0,
            },
            battery: BatteryState {
                label: String::new(),
                low: false,
            },
            time: String::new(),
            bluetooth: BluetoothState {
                label: "",
                active: false,
            },
            wifi: WifiState {
                label: "",
                active: false,
            },
            volume: VolumeState {
                label: "",
                muted: false,
            },
            cooling: CoolingState {
                label: "",
                dim: true,
            },
            mic: MicState {
                label: "",
                muted: false,
            },
            daemons: Vec::new(),
        }))
    });
