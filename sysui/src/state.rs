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
        }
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
        }))
    });
