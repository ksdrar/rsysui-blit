use std::process::Stdio;

use common::cmd;

use crate::plugins::{ComboKey, Entry, ExecuteResult, Match, MatchResult, MatchScore, Plugin, Row};

struct Sink {
    description: String,
    node_name: String,
}

pub struct SinksPlugin {
    default_sink: String,
    sinks: Vec<Sink>,
}

impl Plugin for SinksPlugin {
    fn init() -> Self {
        let mut result = SinksPlugin {
            sinks: Vec::new(),
            default_sink: String::new(),
        };

        result.default_sink = cmd!("pactl", "get-default-sink")
            .output()
            .map(|it| String::from_utf8_lossy(&it.stdout).trim().to_string())
            .unwrap_or_default();

        let Ok(output) = cmd!("pactl", "list", "sinks").output() else {
            return result;
        };

        let Ok(output) = str::from_utf8(&output.stdout) else {
            return result;
        };

        for section in output.split("\n\n") {
            let mut sink = Sink {
                description: String::new(),
                node_name: String::new(),
            };

            for line in section.lines().map(str::trim) {
                if let Some(node_name) = line.strip_prefix("node.name = \"") {
                    sink.node_name = node_name[..node_name.len() - 1].to_string();
                }

                if let Some(node_name) = line.strip_prefix("device.description = \"") {
                    sink.description = node_name[..node_name.len() - 1].to_string();
                }
            }

            if !sink.node_name.is_empty() {
                result.sinks.push(sink);
            }
        }

        result
            .sinks
            .sort_by(|a, b| a.description.cmp(&b.description));

        result
    }

    fn get_matches(&mut self, query: &str) -> Vec<Match> {
        if query == ":sinks" {
            vec![Match {
                score: MatchScore::Exact,
                group_name: "Sound sinks".into(),
                result: MatchResult::Multiple((0..self.sinks.len()).map(Entry::Indexed).collect()),
            }]
        } else {
            Vec::new()
        }
    }

    fn execute_entry(&mut self, entry: Entry) -> ExecuteResult {
        let sink = match entry {
            Entry::Single => unreachable!(),
            Entry::Indexed(i) => &self.sinks[i],
        };

        _ = cmd!("pactl", "set-default-sink", &sink.node_name)
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status();

        ExecuteResult::Refresh
    }

    fn handle_entry_with_combo_key(
        &mut self,
        _entry: Entry,
        _combo_key: ComboKey,
    ) -> ExecuteResult {
        ExecuteResult::None
    }

    fn row(&self, entry: Entry, _icon_scale: usize) -> Row {
        let sink = match entry {
            Entry::Single => unreachable!(),
            Entry::Indexed(i) => &self.sinks[i],
        };

        Row {
            icon: None,
            char_icon: None,
            icon_placeholder: false,
            monospace: false,
            label: format!(
                "{}{}",
                if sink.node_name == self.default_sink {
                    "󰐊  "
                } else {
                    ""
                },
                &sink.description
            ),
        }
    }

    fn refresh(&mut self) {
        self.default_sink = cmd!("pactl", "get-default-sink")
            .output()
            .map(|it| String::from_utf8_lossy(&it.stdout).trim().to_string())
            .unwrap_or_default();
    }
}
