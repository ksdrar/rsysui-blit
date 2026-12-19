use std::process::Stdio;

use common::cmd;
use nucleo_matcher::Utf32Str;

use crate::plugins::{
    ComboKey, Entry, ExecuteResult, Match, MatchResult, MatchScore, Plugin, Row,
    shell::commands_file::save_cmd,
};

pub struct ShellPlugin {
    new_command: String,
    last_commands: Vec<String>,
    matcher: nucleo_matcher::Matcher,
    matcher_char_buf: Vec<char>,
}

impl Plugin for ShellPlugin {
    fn init() -> Self {
        Self {
            new_command: String::new(),
            last_commands: commands_file::read(),
            matcher: nucleo_matcher::Matcher::new(nucleo_matcher::Config::DEFAULT),
            matcher_char_buf: Vec::with_capacity(20),
        }
    }

    fn get_matches(&mut self, query: &str) -> Vec<Match> {
        match query.strip_prefix(":sh") {
            Some(command) => {
                if !command.trim().is_empty() {
                    self.new_command.clear();
                    self.new_command.push_str(command.trim());

                    vec![Match {
                        score: MatchScore::Exact,
                        group_name: "Run shell command".into(),
                        result: MatchResult::Single(Entry::Single),
                    }]
                } else if !self.last_commands.is_empty() {
                    let pattern = nucleo_matcher::pattern::Pattern::new(
                        command,
                        nucleo_matcher::pattern::CaseMatching::Ignore,
                        nucleo_matcher::pattern::Normalization::Never,
                        nucleo_matcher::pattern::AtomKind::Fuzzy,
                    );

                    let matches = {
                        let mut matches = self
                            .last_commands
                            .iter()
                            .enumerate()
                            .filter_map(|(idx, it)| {
                                pattern
                                    .score(
                                        Utf32Str::new(it, &mut self.matcher_char_buf),
                                        &mut self.matcher,
                                    )
                                    .map(|score| (idx, score))
                            })
                            .collect::<Vec<(usize, u32)>>();

                        matches.sort_unstable_by_key(|it| it.1);

                        matches
                    };

                    vec![Match {
                        score: MatchScore::Number(matches.last().unwrap().1),
                        group_name: "Last commands".into(),
                        result: MatchResult::Multiple(
                            matches
                                .iter()
                                .enumerate()
                                .map(|(i, _)| Entry::Indexed(i))
                                .collect(),
                        ),
                    }]
                } else {
                    Vec::new()
                }
            }
            None => {
                let pattern = nucleo_matcher::pattern::Pattern::new(
                    query,
                    nucleo_matcher::pattern::CaseMatching::Ignore,
                    nucleo_matcher::pattern::Normalization::Never,
                    nucleo_matcher::pattern::AtomKind::Fuzzy,
                );

                let matches = {
                    let mut matches = self
                        .last_commands
                        .iter()
                        .enumerate()
                        .filter_map(|(idx, it)| {
                            pattern
                                .score(
                                    Utf32Str::new(it, &mut self.matcher_char_buf),
                                    &mut self.matcher,
                                )
                                .map(|score| (idx, score))
                        })
                        .collect::<Vec<(usize, u32)>>();

                    matches.sort_unstable_by_key(|it| it.1);

                    matches
                };

                if matches.is_empty() {
                    Vec::new()
                } else {
                    vec![Match {
                        group_name: "Previous commands".into(),
                        score: MatchScore::Number(matches[matches.len() - 1].1),
                        result: MatchResult::Multiple(
                            matches
                                .iter()
                                .rev()
                                .map(|(idx, _)| Entry::Indexed(*idx))
                                .collect(),
                        ),
                    }]
                }
            }
        }
    }

    fn execute_entry(&mut self, entry: Entry) -> ExecuteResult {
        let command = match entry {
            Entry::Single => &self.new_command,
            Entry::Indexed(i) => &self.last_commands[i],
        };

        _ = cmd!("/usr/bin/sh", "-c", command)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn();

        save_cmd(command);

        ExecuteResult::Exit
    }

    fn handle_entry_with_combo_key(&mut self, entry: Entry, combo_key: ComboKey) -> ExecuteResult {
        match combo_key {
            ComboKey::Ctrl('d') => {
                let command = match entry {
                    Entry::Single => &self.new_command,
                    Entry::Indexed(i) => &self.last_commands[i],
                };

                self.last_commands = commands_file::delete_cmd(command);

                ExecuteResult::Refresh
            }
            ComboKey::Ctrl('f') => {
                let command = match entry {
                    Entry::Single => &self.new_command,
                    Entry::Indexed(i) => &self.last_commands[i],
                };

                ExecuteResult::RefreshWith(format!(":sh {command}"))
            }
            _ => ExecuteResult::None,
        }
    }

    fn row(&self, entry: Entry, _icon_scale: usize) -> Row {
        let command = match entry {
            Entry::Single => &self.new_command,
            Entry::Indexed(i) => &self.last_commands[i],
        };

        Row {
            icon: None,
            char_icon: None,
            label: command.clone(),
            icon_placeholder: false,
            monospace: true,
        }
    }

    fn refresh(&mut self) {}
}

mod commands_file {
    use crate::settings::SETTINGS;

    pub fn read() -> Vec<String> {
        let Ok(file) = std::fs::read_to_string(&SETTINGS.launcher.shell.history_path) else {
            return Vec::new();
        };

        let mut result = Vec::with_capacity(6);

        for line in file.lines().rev() {
            result.push(line.trim().to_string());
        }

        result
    }

    pub fn save_cmd(cmd: &str) -> Vec<String> {
        let mut result = Vec::with_capacity(6);

        result.push(cmd.trim().to_string());

        if let Ok(file) = std::fs::read_to_string(&SETTINGS.launcher.shell.history_path) {
            for line in file.lines().rev() {
                if line.trim() != cmd {
                    result.push(line.trim().to_string());
                }
            }
        };

        result.reverse();

        _ = std::fs::write(&SETTINGS.launcher.shell.history_path, result.join("\n"));

        result
    }

    pub fn delete_cmd(cmd: &str) -> Vec<String> {
        let Ok(file) = std::fs::read_to_string(&SETTINGS.launcher.shell.history_path) else {
            return Vec::new();
        };

        let mut result = Vec::with_capacity(6);

        for line in file.lines() {
            if line.trim() != cmd {
                result.push(line.trim());
            }
        }

        _ = std::fs::write(&SETTINGS.launcher.shell.history_path, result.join("\n"));

        result.into_iter().rev().map(str::to_string).collect()
    }
}
