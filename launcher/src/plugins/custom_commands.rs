use std::{collections::HashMap, process::Stdio};

use common::{cmd, icons};
use nucleo_matcher::Utf32Str;

use crate::{
    plugins::{ComboKey, Entry, ExecuteResult, Match, MatchResult, MatchScore, Plugin, Row},
    settings::{CustomCommand, CustomCommandsGroup, SETTINGS},
};

pub struct CustomCommandsPlugin {
    prefixes: HashMap<&'static str, &'static CustomCommandsGroup>,
    matcher: nucleo_matcher::Matcher,
    matcher_char_buf: Vec<char>,
}

impl CustomCommandsPlugin {
    fn find_command_by_entry(&self, entry: Entry) -> (&CustomCommand, ExecuteResult) {
        match entry {
            Entry::Indexed(i) => {
                for g in &SETTINGS.launcher.custom_commands {
                    if g.start_index <= i && i < g.start_index + g.commands.len() {
                        return (&g.commands[i - g.start_index], g.execute_action.clone());
                    }
                }

                unreachable!()
            }
            _ => unreachable!(),
        }
    }
}

impl Plugin for CustomCommandsPlugin {
    fn init() -> Self {
        let mut prefixes = HashMap::new();

        for g in &SETTINGS.launcher.custom_commands {
            if let Some(p) = &g.prefix {
                prefixes.insert(p.as_str(), g);
            }
        }

        Self {
            prefixes,
            matcher: nucleo_matcher::Matcher::new(nucleo_matcher::Config::DEFAULT),
            matcher_char_buf: Vec::with_capacity(20),
        }
    }

    fn get_matches(&mut self, query: &str) -> Vec<Match> {
        match self.prefixes.get(query) {
            Some(group) => {
                vec![Match {
                    group_name: group.name.clone(),
                    score: MatchScore::Exact,
                    result: MatchResult::Multiple(
                        (group.start_index..group.start_index + group.commands.len())
                            .map(Entry::Indexed)
                            .collect(),
                    ),
                }]
            }
            None => {
                let pattern = nucleo_matcher::pattern::Pattern::new(
                    query,
                    nucleo_matcher::pattern::CaseMatching::Ignore,
                    nucleo_matcher::pattern::Normalization::Never,
                    nucleo_matcher::pattern::AtomKind::Fuzzy,
                );

                let matches = {
                    let mut matches = Vec::new();

                    let mut idx: usize = 0;

                    for g in &SETTINGS.launcher.custom_commands {
                        let mut v = Vec::new();

                        for c in &g.commands {
                            if let Some(score) = pattern.score(
                                Utf32Str::new(&c.name, &mut self.matcher_char_buf),
                                &mut self.matcher,
                            ) {
                                v.push((idx, score));
                            }

                            idx += 1;
                        }

                        v.sort_unstable_by_key(|it| it.1);

                        if !v.is_empty() {
                            matches.push((&g.name, v));
                        }
                    }

                    matches
                };

                if matches.is_empty() {
                    Vec::new()
                } else {
                    matches
                        .iter()
                        .map(|it| Match {
                            group_name: it.0.into(),
                            score: MatchScore::Number(it.1[it.1.len() - 1].1),
                            result: MatchResult::Multiple(
                                it.1.iter().map(|(idx, _)| Entry::Indexed(*idx)).collect(),
                            ),
                        })
                        .collect()
                }
            }
        }
    }

    fn execute_entry(&mut self, entry: Entry) -> ExecuteResult {
        let (command, execute_result) = self.find_command_by_entry(entry);

        _ = cmd!("/usr/bin/sh", "-c", &command.exec)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn();

        execute_result
    }

    fn handle_entry_with_combo_key(&mut self, _: Entry, _: ComboKey) -> ExecuteResult {
        ExecuteResult::None
    }

    fn row(&self, entry: Entry, icon_scale: usize) -> Row {
        let (command, _) = self.find_command_by_entry(entry);

        let icon = command
            .icon
            .as_deref()
            .and_then(|icon| icons::find(icon, 20, icon_scale));

        let char_icon = if command.icon.is_some() {
            None
        } else {
            command.char_icon.clone()
        };

        Row {
            icon,
            char_icon,
            label: command.name.clone(),
            icon_placeholder: true,
            monospace: false,
        }
    }

    fn refresh(&mut self) {}
}
