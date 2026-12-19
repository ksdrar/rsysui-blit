use std::{cmp::Reverse, collections::BinaryHeap, process::Stdio};

use crate::plugins::{ComboKey, Entry, ExecuteResult, Match, MatchResult, MatchScore, Plugin, Row};
use common::{cmd, icons};
use nucleo_matcher::Utf32Str;
use serde::{Deserialize, Serialize};

#[derive(Serialize, Deserialize)]
struct App {
    name: String,
    exec: String,
    generic_name: Option<String>,
    icon: Option<String>,
    terminal: bool,
    keywords: Vec<String>,
}

#[derive(Serialize, Deserialize)]
pub struct CachedApp {
    app: App,
    times_opened: usize,
}

#[derive(Clone, Copy, PartialEq, Eq)]
struct BinaryHeapEntry {
    score: u32,
    times_opened: usize,
    index: usize,
}

impl PartialOrd for BinaryHeapEntry {
    fn partial_cmp(&self, other: &Self) -> Option<std::cmp::Ordering> {
        self.cmp(other).into()
    }
}

impl Ord for BinaryHeapEntry {
    fn cmp(&self, other: &Self) -> std::cmp::Ordering {
        self.score
            .cmp(&other.score)
            .then(self.times_opened.cmp(&other.times_opened))
            .then(self.index.cmp(&other.index))
    }
}

pub struct ApplicationsPlugin {
    cache: read_applications::Cache,
    binary_heap: BinaryHeap<Reverse<BinaryHeapEntry>>,
    matcher: nucleo_matcher::Matcher,
    matcher_char_buf: Vec<char>,
}

impl Plugin for ApplicationsPlugin {
    fn init() -> Self {
        let cache = read_applications::get();

        Self {
            binary_heap: BinaryHeap::with_capacity(6 + 1),
            cache,
            matcher: nucleo_matcher::Matcher::new(nucleo_matcher::Config::DEFAULT),
            matcher_char_buf: Vec::with_capacity(20),
        }
    }

    fn get_matches(&mut self, query: &str) -> Vec<Match> {
        let pattern = nucleo_matcher::pattern::Pattern::new(
            query,
            nucleo_matcher::pattern::CaseMatching::Ignore,
            nucleo_matcher::pattern::Normalization::Never,
            nucleo_matcher::pattern::AtomKind::Fuzzy,
        );

        self.binary_heap.clear();

        for (idx, cached) in self.cache.apps.iter().enumerate() {
            let entry = &cached.app;
            let mut max_score = pattern.score(
                Utf32Str::new(&entry.name, &mut self.matcher_char_buf),
                &mut self.matcher,
            );

            if let Some(generic_name) = &entry.generic_name {
                let generic_name_score = pattern.score(
                    Utf32Str::new(generic_name, &mut self.matcher_char_buf),
                    &mut self.matcher,
                );
                max_score = max_score.max(generic_name_score.map(|it| it * 5 / 10));
            }

            for keyword in &entry.keywords {
                let keyword_score = pattern.score(
                    Utf32Str::new(keyword, &mut self.matcher_char_buf),
                    &mut self.matcher,
                );
                max_score = max_score.max(keyword_score.map(|it| it * 7 / 10));
            }

            if let Some(score) = max_score {
                self.binary_heap.push(Reverse(BinaryHeapEntry {
                    score,
                    times_opened: cached.times_opened,
                    index: idx,
                }));

                if self.binary_heap.len() > 6 {
                    self.binary_heap.pop();
                }
            }
        }

        let top_matches: Vec<BinaryHeapEntry> = std::mem::take(&mut self.binary_heap)
            .into_sorted_vec()
            .into_iter()
            .map(|Reverse(entry)| entry)
            .collect();

        if top_matches.is_empty() {
            Vec::new()
        } else {
            vec![Match {
                group_name: "Applications".into(),
                score: MatchScore::Number(top_matches[0].score),
                result: MatchResult::Multiple(
                    top_matches
                        .into_iter()
                        .map(|entry| Entry::Indexed(entry.index))
                        .collect(),
                ),
            }]
        }
    }

    fn execute_entry(&mut self, entry: Entry) -> ExecuteResult {
        match entry {
            Entry::Indexed(index) => {
                self.cache.apps[index].times_opened += 1;
                self.cache.save();

                let app = &self.cache.apps[index].app;

                if app.terminal {
                    let terminal = std::env::var("TERMINAL").unwrap_or_else(|_| "kitty".into());

                    _ = cmd!(terminal, &app.exec)
                        .stdout(Stdio::null())
                        .stderr(Stdio::null())
                        .spawn();
                } else {
                    _ = cmd!("/usr/bin/sh", "-c", &app.exec)
                        .stdin(Stdio::null())
                        .stdout(Stdio::null())
                        .stderr(Stdio::null())
                        .spawn();
                }

                ExecuteResult::Exit
            }
            _ => unreachable!(),
        }
    }

    fn handle_entry_with_combo_key(&mut self, _: Entry, _: ComboKey) -> ExecuteResult {
        ExecuteResult::None
    }

    fn row(&self, entry: Entry, icon_scale: usize) -> Row {
        let app = match entry {
            Entry::Indexed(index) => &self.cache.apps[index].app,
            _ => unreachable!(),
        };

        let icon = app.icon.as_deref().and_then(|icon| {
            if icon.contains('/') {
                icons::icon_from_path(std::path::Path::new(icon))
            } else {
                icons::find(icon, 20, icon_scale)
            }
        });

        Row {
            icon,
            char_icon: None,
            label: app.name.clone(),
            icon_placeholder: true,
            monospace: false,
        }
    }

    fn refresh(&mut self) {}
}

mod read_applications {
    use std::{collections::HashMap, io::Read, time::UNIX_EPOCH};

    use serde::{Deserialize, Serialize};

    use crate::{
        plugins::applications::{App, CachedApp},
        settings::SETTINGS,
    };

    fn home() -> String {
        std::env::var("HOME").unwrap_or_default()
    }

    #[derive(Serialize, Deserialize)]
    pub struct Cache {
        pub apps: Vec<CachedApp>,
        last_modified: Vec<(String, u64)>,
        desktop_files: Vec<(String, u64)>,
    }

    impl Cache {
        pub fn save(&self) {
            if let Ok(serialized) = postcard::to_allocvec(self) {
                _ = std::fs::write(&SETTINGS.launcher.applications.cache_path, serialized);
            }
        }
    }

    pub fn get() -> Cache {
        let data_dirs = {
            let mut dirs = Vec::with_capacity(10);

            dirs.push(
                std::env::var("XDG_DATA_HOME")
                    .unwrap_or_else(|_| format!("{}/.local/share/applications", home())),
            );

            let env_data_dirs = std::env::var("XDG_DATA_DIRS");

            let env_data_dirs: &str = env_data_dirs
                .as_ref()
                .map(|it| it.as_str())
                .unwrap_or("/usr/local/share/:/usr/share/");

            for dir in env_data_dirs.split(":") {
                dirs.push(format!("{}/applications", dir));
            }

            dirs
        };

        let cached_data: Option<Cache> = std::fs::read(&SETTINGS.launcher.applications.cache_path)
            .ok()
            .and_then(|data| postcard::from_bytes(&data).ok());

        let current_dirs = data_dirs
            .iter()
            .map(|it| {
                (
                    it.clone(),
                    std::fs::metadata(it)
                        .and_then(|metadata| metadata.modified())
                        .ok()
                        .and_then(|time| time.duration_since(UNIX_EPOCH).ok())
                        .map(|duration| duration.as_secs())
                        .unwrap_or(0),
                )
            })
            .collect::<Vec<_>>();

        let current_desktop_files = desktop_file_mtimes(&data_dirs);

        let should_recreate_cache = cached_data.as_ref().is_none_or(|cache| {
            cache.last_modified != current_dirs || cache.desktop_files != current_desktop_files
        });

        if should_recreate_cache {
            println!("[launcher:applications] cache miss");

            let previous_times_opened = cached_data
                .map(|cache| {
                    cache
                        .apps
                        .into_iter()
                        .map(|it| (it.app.name, it.times_opened))
                        .collect::<HashMap<_, _>>()
                })
                .unwrap_or_default();

            let cache = Cache {
                apps: get_applications(&data_dirs)
                    .into_iter()
                    .map(|app| CachedApp {
                        times_opened: previous_times_opened.get(&app.name).copied().unwrap_or(0),
                        app,
                    })
                    .collect(),
                last_modified: current_dirs,
                desktop_files: current_desktop_files,
            };

            cache.save();

            cache
        } else {
            println!("[launcher:applications] cache hit");

            cached_data.unwrap()
        }
    }

    fn desktop_file_mtimes(data_dirs: &[String]) -> Vec<(String, u64)> {
        let mut files = Vec::new();

        for dir in data_dirs {
            let Ok(entries) = std::fs::read_dir(dir) else {
                continue;
            };

            for entry in entries.flatten() {
                let path = entry.path();

                if path
                    .extension()
                    .is_none_or(|extension| extension != "desktop")
                {
                    continue;
                }

                let modified = std::fs::metadata(&path)
                    .and_then(|metadata| metadata.modified())
                    .ok()
                    .and_then(|time| time.duration_since(UNIX_EPOCH).ok())
                    .map(|duration| duration.as_secs())
                    .unwrap_or(0);

                files.push((path.to_string_lossy().into_owned(), modified));
            }
        }

        files.sort();

        files
    }

    fn get_applications(data_dirs: &[String]) -> Vec<App> {
        let mut buf = String::with_capacity(8192);
        let mut apps: HashMap<String, App> = HashMap::with_capacity(100);

        for dir in data_dirs {
            add_entries_from_dir(&mut buf, &mut apps, dir);
        }

        let mut apps = apps.into_values().collect::<Vec<App>>();

        apps.sort_by(|a, b| a.name.cmp(&b.name));

        apps
    }

    fn add_entries_from_dir(buf: &mut String, map: &mut HashMap<String, App>, path: &str) {
        if let Ok(dir) = std::fs::read_dir(path) {
            for dir_entry in dir.flatten() {
                if dir_entry
                    .file_name()
                    .to_str()
                    .map(|it| it.ends_with(".desktop"))
                    .is_some()
                    && let Ok(mut file) = std::fs::File::open(dir_entry.path())
                {
                    buf.clear();
                    if file.read_to_string(buf).is_ok() {
                        let mut lines = buf.lines();

                        if let Some(entry) = parse_desktop_entry(&mut lines)
                            && !map.contains_key(&entry.name)
                        {
                            map.insert(entry.name.clone(), entry);
                        }
                    }
                }
            }
        }
    }

    static FIELD_CODE_LIST: &[char] = &[
        'f', 'F', 'u', 'U', 'd', 'D', 'n', 'N', 'i', 'c', 'k', 'v', 'm',
    ];

    fn parse_desktop_entry<'a>(mut lines: impl Iterator<Item = &'a str>) -> Option<App> {
        let mut name: Option<String> = None;
        let mut generic_name: Option<String> = None;
        let mut exec: Option<String> = None;
        let mut icon: Option<String> = None;
        let mut keywords: Vec<String> = Vec::new();
        let mut terminal: bool = false;

        while let Some(line) = lines.next() {
            if line.trim().starts_with("[Desktop Entry]") {
                for line in lines.by_ref() {
                    let line = line.trim();

                    if line.starts_with("[") {
                        break;
                    }

                    if let Some((key, value)) =
                        line.split_once("=").map(|(a, b)| (a.trim(), b.trim()))
                    {
                        if (key == "NoDisplay" || key == "Hidden") && value == "true" {
                            return None;
                        }

                        match key {
                            "Name" if !value.is_empty() => name = Some(value.to_string()),
                            "GenericName" if !value.is_empty() => {
                                generic_name = Some(value.to_string())
                            }
                            "Icon" if !value.is_empty() => icon = Some(value.to_string()),
                            "Terminal" => terminal = value == "true",
                            "Exec" if !value.is_empty() => {
                                let mut result = String::with_capacity(value.len());

                                let mut chars = value.chars().peekable();

                                while let Some(char) = chars.next() {
                                    if char == '%' {
                                        match chars.peek().copied() {
                                            Some('%') => {
                                                chars.next();
                                                result.push('%');
                                            }
                                            Some(code) if FIELD_CODE_LIST.contains(&code) => {
                                                chars.next();
                                            }
                                            _ => result.push('%'),
                                        }
                                    } else {
                                        result.push(char);
                                    }
                                }

                                exec = Some(result);
                            }
                            "Keywords" if !value.is_empty() => {
                                let mut current_keyword = String::new();
                                let mut chars = value.chars().peekable();
                                while let Some(c) = chars.next() {
                                    match c {
                                        '\\' => {
                                            if let Some(';') = chars.peek() {
                                                chars.next();
                                                current_keyword.push(';');
                                            } else {
                                                current_keyword.push('\\');
                                            }
                                        }
                                        ';' => {
                                            let trimmed = current_keyword.trim();
                                            if !trimmed.is_empty() {
                                                keywords.push(trimmed.to_string());
                                            }
                                            current_keyword.clear();
                                        }
                                        _ => {
                                            current_keyword.push(c);
                                        }
                                    }
                                }
                                let trimmed = current_keyword.trim();
                                if !trimmed.is_empty() {
                                    keywords.push(trimmed.to_string());
                                }
                            }
                            _ => {}
                        }
                    }
                }
            }
        }

        if name.is_none() || exec.is_none() {
            return None;
        }

        Some(App {
            name: name.unwrap(),
            generic_name,
            icon,
            exec: exec.unwrap(),
            terminal,
            keywords,
        })
    }

    #[cfg(test)]
    mod tests {
        use super::{App, parse_desktop_entry};

        fn parse(contents: &str) -> Option<App> {
            parse_desktop_entry(&mut contents.lines())
        }

        #[test]
        fn exec_keeps_literal_percent_and_drops_field_codes() {
            let app = parse("[Desktop Entry]\nName=Test\nExec=echo 100%% %f\n").unwrap();

            assert_eq!(app.exec.trim_end(), "echo 100%");
        }

        #[test]
        fn hidden_and_nodisplay_entries_are_skipped() {
            assert!(parse("[Desktop Entry]\nName=Test\nExec=run\nHidden=true\n").is_none());
            assert!(parse("[Desktop Entry]\nName=Test\nExec=run\nNoDisplay=true\n").is_none());
        }
    }
}
