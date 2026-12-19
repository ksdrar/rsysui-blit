use std::process::Stdio;

use common::cmd;

use crate::plugins::{ComboKey, Entry, ExecuteResult, Match, MatchResult, MatchScore, Plugin, Row};

pub struct RinkPlugin {
    result: String,
    rink_ctx: rink_core::Context,
}

impl Plugin for RinkPlugin {
    fn init() -> Self {
        Self {
            result: String::new(),
            rink_ctx: rink_core::Context::new(),
        }
    }

    fn get_matches(&mut self, query: &str) -> Vec<Match> {
        rink_core::one_line(&mut self.rink_ctx, query)
            .ok()
            .map(|it| {
                self.result = it;

                vec![Match {
                    score: MatchScore::Exact,
                    group_name: "Rink".into(),
                    result: MatchResult::Single(Entry::Single),
                }]
            })
            .unwrap_or_default()
    }

    fn execute_entry(&mut self, _: Entry) -> ExecuteResult {
        _ = cmd!("wl-copy", &self.result)
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status();

        ExecuteResult::None
    }

    fn handle_entry_with_combo_key(&mut self, _: Entry, _: ComboKey) -> ExecuteResult {
        ExecuteResult::None
    }

    fn row(&self, _: Entry, _icon_scale: usize) -> Row {
        Row {
            icon: None,
            char_icon: None,
            label: self.result.clone(),
            icon_placeholder: false,
            monospace: true,
        }
    }

    fn refresh(&mut self) {}
}
