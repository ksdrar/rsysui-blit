use std::{
    collections::{HashMap, HashSet},
    fs,
    path::Path,
    sync::{LazyLock, Mutex},
    time::UNIX_EPOCH,
};

use serde::{Deserialize, Serialize};

use crate::settings::SETTINGS;

mod decode;

pub use decode::decode;

#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Icon {
    Png(String),
    Svg(String),
}

#[derive(Clone, Debug, Serialize, Deserialize)]
enum DirectoryType {
    Scalable,
    Fixed,
    Threshold,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Theme {
    parents: Vec<Theme>,
    dirs: Vec<ThemeDir>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
struct ThemeDir {
    scale: usize,
    size: usize,
    max_size: usize,
    min_size: usize,
    threshold: usize,
    dir_type: DirectoryType,
    children: HashMap<String, Icon>,
}

const CACHE_VERSION: u32 = 1;

#[derive(Serialize, Deserialize)]
struct Cache {
    version: u32,
    theme_name: String,
    theme: Theme,
    themeless_icons: HashMap<String, Icon>,
    last_modified: HashMap<String, u64>,
    themeless_dirs_modified: HashMap<String, u64>,
}

static XDG_DATA_DIRS: LazyLock<Vec<String>> = LazyLock::new(|| {
    let mut data_dirs: Vec<String> = Vec::with_capacity(10);

    match std::env::var("XDG_DATA_HOME") {
        Ok(data_home) => data_dirs.push(format!("{}/icons", data_home)),
        Err(_) => data_dirs.push(format!(
            "{}/.local/share/icons",
            std::env::var("HOME").expect("$HOME is not defined")
        )),
    }

    let env_data_dirs = std::env::var("XDG_DATA_DIRS");

    let env_data_dirs = env_data_dirs
        .as_ref()
        .map(|it| it.as_str())
        .unwrap_or("/usr/local/share/:/usr/share/");

    for dir in env_data_dirs.split(":") {
        data_dirs.push(format!("{}/icons", dir));
    }

    data_dirs.push("/usr/share/pixmaps".to_string());

    data_dirs
});

fn cache_file() -> String {
    format!(
        "{}/.cache/ksdrar.launcher.icons",
        std::env::var("HOME").expect("$HOME is not defined")
    )
}

/// newest modification time of `path` and its directories, up to `depth` levels down
fn latest_mtime(path: &Path, depth: u32) -> Option<u64> {
    let metadata = fs::metadata(path).ok()?;

    let mut latest = metadata
        .modified()
        .ok()?
        .duration_since(UNIX_EPOCH)
        .ok()?
        .as_secs();

    if depth > 0 && metadata.is_dir() {
        for entry in fs::read_dir(path).ok()?.flatten() {
            let Ok(file_type) = entry.file_type() else {
                continue;
            };

            if file_type.is_dir()
                && let Some(mtime) = latest_mtime(&entry.path(), depth - 1)
            {
                latest = latest.max(mtime);
            }
        }
    }

    Some(latest)
}

fn data_dir_mtimes() -> HashMap<String, u64> {
    XDG_DATA_DIRS
        .iter()
        .filter_map(|dir| latest_mtime(Path::new(dir), 3).map(|mtime| (dir.clone(), mtime)))
        .collect()
}

fn parse_themeless_icons() -> HashMap<String, Icon> {
    let mut results: HashMap<String, Icon> = HashMap::new();

    let mut read_dir = |path: &str| {
        if let Ok(dir) = std::fs::read_dir(path) {
            for child in dir.flatten() {
                let path = child.path();
                let result = icon_type_from_path(&path);

                match result {
                    (None, _) => {}
                    (Some(icon), Some(name)) => {
                        if !results.contains_key(name) {
                            results.insert(name.to_string(), icon);
                        }
                    }
                    _ => {}
                }
            }
        }
    };

    for data_dir in XDG_DATA_DIRS.iter() {
        read_dir(data_dir);
    }

    results
}

#[derive(Default)]
struct ThemeCtx {
    memo: HashMap<String, Option<Theme>>,
    visiting: HashSet<String>,
}

fn parse_theme(theme: &str) -> Option<Theme> {
    parse_theme_with(theme, &mut ThemeCtx::default())
}

fn parse_theme_with(theme: &str, ctx: &mut ThemeCtx) -> Option<Theme> {
    if let Some(cached) = ctx.memo.get(theme) {
        return cached.clone();
    }

    // a cycle in Inherits would otherwise recurse forever
    if !ctx.visiting.insert(theme.to_string()) {
        return None;
    }

    let mut merged: Option<Theme> = None;

    for data_dir in XDG_DATA_DIRS.iter() {
        let path = format!("{}/{}/index.theme", data_dir, theme);

        if let Ok(theme_file) = std::fs::read_to_string(&path) {
            let theme_path = &path[0..path.len() - 12];

            if let Some(theme) = parse_theme_helper(theme_path, &theme_file, ctx) {
                match &mut merged {
                    Some(merged) => merged.dirs.extend(theme.dirs),
                    None => merged = Some(theme),
                }
            }
        }
    }

    ctx.visiting.remove(theme);
    ctx.memo.insert(theme.to_string(), merged.clone());

    merged
}

static THEME_INDEX_FILE: LazyLock<Mutex<HashMap<String, String>>> =
    LazyLock::new(|| Mutex::new(HashMap::new()));

fn parse_parent_theme(theme: &str, ctx: &mut ThemeCtx) -> Vec<Theme> {
    let mut results = Vec::new();

    let theme_file = 'blk: {
        let mut theme_index = THEME_INDEX_FILE.lock().unwrap();

        if !theme_index.contains_key(theme) {
            for data_dir in XDG_DATA_DIRS.iter() {
                let path = format!("{}/{}/index.theme", data_dir, theme);

                if let Ok(theme_file) = std::fs::read_to_string(&path) {
                    theme_index.insert(theme.to_string(), theme_file);
                }
            }
        }

        if !theme_index.contains_key(theme) {
            break 'blk None;
        }

        Some(theme_index[theme].clone())
    };

    let Some(theme_file) = theme_file else {
        return results;
    };

    for data_dir in XDG_DATA_DIRS.iter() {
        let path = format!("{}/{}", data_dir, theme);

        if let Some(theme) = parse_theme_helper(&path, &theme_file, ctx) {
            results.push(theme);
        }
    }

    results
}

fn parse_theme_helper(theme_path: &str, theme_file: &str, ctx: &mut ThemeCtx) -> Option<Theme> {
    let mut parents: Vec<Theme> = Vec::new();
    let mut dirs: HashSet<&str> = HashSet::new();
    let mut theme_dirs: Vec<ThemeDir> = Vec::new();

    let mut lines = theme_file.lines().map(|it| it.trim()).peekable();

    while let Some(line) = lines.next() {
        if line == "[Icon Theme]"
            && let Some(next) = lines.peek()
        {
            if next.starts_with("[") {
                continue;
            }

            while let Some(line) = lines.next() {
                if let Some((key, value)) = line.split_once("=").map(|(a, b)| (a.trim(), b.trim()))
                {
                    match key {
                        "Inherits" => {
                            let mut p: Vec<&str> = value.split(",").map(str::trim).collect();

                            if !p.contains(&"hicolor") {
                                p.push("hicolor");
                            }

                            parents = p
                                .iter()
                                .flat_map(|it| parse_parent_theme(it, ctx))
                                .collect()
                        }
                        "Directories" => {
                            for dir in value.split(",") {
                                dirs.insert(dir);
                            }
                        }
                        _ => {}
                    }
                }

                if let Some(next) = lines.peek()
                    && next.starts_with("[")
                {
                    break;
                }
            }
        }

        if line.len() > 2 && dirs.contains(&line[1..line.len() - 1]) {
            let dir_name = &line[1..line.len() - 1];

            if let Ok(dir) = std::fs::read_dir(format!("{}/{}", theme_path, dir_name)) {
                let mut theme_dir = ThemeDir {
                    scale: 1,
                    size: 0,
                    max_size: 0,
                    min_size: 0,
                    threshold: 2,
                    dir_type: DirectoryType::Threshold,
                    children: HashMap::new(),
                };

                if let Some(next) = lines.peek() {
                    if next.starts_with("[") {
                        break;
                    }

                    while let Some(line) = lines.next() {
                        if let Some((key, value)) =
                            line.split_once("=").map(|(a, b)| (a.trim(), b.trim()))
                        {
                            match key {
                                "Size" => theme_dir.size = value.parse().unwrap_or_default(),
                                "Scale" => theme_dir.scale = value.parse().unwrap_or(1),
                                "MinSize" => theme_dir.min_size = value.parse().unwrap_or_default(),
                                "MaxSize" => theme_dir.max_size = value.parse().unwrap_or_default(),
                                "Threshold" => theme_dir.threshold = value.parse().unwrap_or(2),
                                "Type" => {
                                    theme_dir.dir_type = match value {
                                        "Fixed" => DirectoryType::Fixed,
                                        "Scalable" => DirectoryType::Scalable,
                                        _ => DirectoryType::Threshold,
                                    }
                                }
                                _ => {}
                            }
                        }

                        if let Some(next) = lines.peek()
                            && next.starts_with("[")
                        {
                            break;
                        }
                    }
                }

                if theme_dir.size == 0 {
                    continue;
                }

                if theme_dir.min_size == 0 {
                    theme_dir.min_size = theme_dir.size;
                }

                if theme_dir.max_size == 0 {
                    theme_dir.max_size = theme_dir.size;
                }

                for child in dir.flatten() {
                    let path = child.path();

                    let result = icon_type_from_path(&path);

                    match result {
                        (None, _) => {}
                        (Some(icon), Some(name)) => {
                            let keep_existing =
                                matches!(theme_dir.children.get(name), Some(Icon::Svg(_)));

                            if !keep_existing {
                                theme_dir.children.insert(name.to_string(), icon);
                            }
                        }
                        _ => {}
                    }
                }

                if theme_dir.children.is_empty() {
                    continue;
                }

                if lines.peek().is_none_or(|it| it.starts_with("[")) {
                    theme_dirs.push(theme_dir);
                    continue;
                }
            }
        }
    }

    if theme_dirs.is_empty() {
        return None;
    }

    Some(Theme {
        parents,
        dirs: theme_dirs,
    })
}

fn find_icon<'a>(
    icon: &'a str,
    size: usize,
    scale: usize,
    theme: &'a Theme,
    themeless_icons: &'a HashMap<String, Icon>,
) -> Option<&'a Icon> {
    find_icon_helper(icon, size, scale, theme).or_else(|| themeless_icons.get(icon))
}

fn find_icon_helper<'a>(
    icon: &'a str,
    size: usize,
    scale: usize,
    theme: &'a Theme,
) -> Option<&'a Icon> {
    if let Some(file_name) = lookup_icon(icon, size, scale, theme) {
        return Some(file_name);
    };

    for parent in &theme.parents {
        if let Some(file_name) = lookup_icon(icon, size, scale, parent) {
            return Some(file_name);
        };
    }

    None
}

fn lookup_icon<'a>(
    icon_name: &'a str,
    size: usize,
    scale: usize,
    theme: &'a Theme,
) -> Option<&'a Icon> {
    for theme_dir in &theme.dirs {
        if let Some(icon) = theme_dir.children.get(icon_name)
            && directory_matches_size(theme_dir, size, scale)
        {
            return Some(icon);
        }
    }

    let mut min_distance: usize = usize::MAX;
    let mut nearest_icon: Option<&'a Icon> = None;

    for theme_dir in &theme.dirs {
        if let Some(icon) = theme_dir.children.get(icon_name) {
            let distance = directory_size_distance(theme_dir, size, scale);

            if distance < min_distance {
                nearest_icon = Some(icon);
                min_distance = distance;
            }
        }
    }

    nearest_icon
}

fn directory_matches_size(dir: &ThemeDir, icon_size: usize, icon_scale: usize) -> bool {
    if dir.scale != icon_scale {
        return false;
    }

    match dir.dir_type {
        DirectoryType::Fixed => dir.size == icon_size,
        DirectoryType::Scalable => dir.min_size <= icon_size && icon_size <= dir.max_size,
        DirectoryType::Threshold => {
            dir.size.saturating_sub(dir.threshold) <= icon_size
                && icon_size <= dir.size.saturating_add(dir.threshold)
        }
    }
}

fn directory_size_distance(dir: &ThemeDir, icon_size: usize, icon_scale: usize) -> usize {
    match dir.dir_type {
        DirectoryType::Fixed => {
            (((dir.size * dir.scale) as f64) - ((icon_size * icon_scale) as f64)).abs() as usize
        }
        DirectoryType::Scalable => {
            if icon_size * icon_scale < dir.min_size * dir.scale {
                dir.min_size * dir.scale - icon_size * icon_scale
            } else {
                (icon_size * icon_scale).saturating_sub(dir.max_size * dir.scale)
            }
        }
        DirectoryType::Threshold => {
            if icon_size * icon_scale < dir.size.saturating_sub(dir.threshold) * dir.scale {
                dir.min_size * dir.scale - icon_size * icon_scale
            } else if icon_size * icon_scale > dir.size.saturating_add(dir.threshold) * dir.scale {
                icon_size * icon_scale - dir.max_size * dir.scale
            } else {
                0
            }
        }
    }
}

pub fn icon_type_from_path(path: &Path) -> (Option<Icon>, Option<&str>) {
    if !path.is_file() {
        return (None, None);
    }

    let Some(Some(file_name)) = path.file_name().map(|it| it.to_str()) else {
        return (None, None);
    };

    if file_name.len() <= 4 {
        return (None, None);
    }

    let Some(path_str) = path.to_str() else {
        return (None, None);
    };

    let extension = &file_name[file_name.len() - 4..];
    let file_name = &file_name[..file_name.len() - 4];

    if extension == ".png" {
        return (Some(Icon::Png(path_str.to_string())), Some(file_name));
    } else if extension == ".svg" {
        return (Some(Icon::Svg(path_str.to_string())), Some(file_name));
    }

    (None, None)
}

pub fn icon_from_path(path: &Path) -> Option<Icon> {
    icon_type_from_path(path).0
}

static ICONS: LazyLock<(Theme, HashMap<String, Icon>)> = LazyLock::new(init_icons);

/// parses the icon theme now instead of on the first lookup
pub fn init() {
    _ = &*ICONS;
}

pub fn find(icon: &str, size: usize, scale: usize) -> Option<Icon> {
    let (theme, themeless_icons) = &*ICONS;

    find_icon(icon, size, scale, theme, themeless_icons).cloned()
}

fn init_icons() -> (Theme, HashMap<String, Icon>) {
    let cache_path = cache_file();

    let cached_data: Option<Cache> = fs::read(&cache_path)
        .ok()
        .and_then(|data| postcard::from_bytes(&data).ok());

    let current_dirs = data_dir_mtimes();
    let current_themeless_dirs = current_dirs.clone();

    let should_recreate_cache = cached_data.as_ref().is_none_or(|it| {
        it.version != CACHE_VERSION
            || it.theme_name != SETTINGS.icon_theme
            || it.last_modified != current_dirs
            || it.themeless_dirs_modified != current_themeless_dirs
    });

    let cache = if should_recreate_cache {
        println!("[launcher:icons] cache miss");

        let theme = parse_theme(&SETTINGS.icon_theme).unwrap_or_else(|| {
            parse_theme("hicolor").unwrap_or(Theme {
                parents: Vec::new(),
                dirs: Vec::new(),
            })
        });

        let themeless_icons = parse_themeless_icons();

        let cache = Cache {
            version: CACHE_VERSION,
            theme_name: SETTINGS.icon_theme.clone(),
            theme,
            themeless_icons,
            last_modified: current_dirs,
            themeless_dirs_modified: current_themeless_dirs,
        };

        if let Ok(serialized) = postcard::to_allocvec(&cache) {
            if let Some(parent) = Path::new(&cache_path).parent() {
                let _ = fs::create_dir_all(parent);
            }

            let _ = fs::write(&cache_path, serialized);
        }

        cache
    } else {
        println!("[launcher:hit] cache hit");

        cached_data.unwrap()
    };

    (cache.theme, cache.themeless_icons)
}

#[cfg(test)]
mod tests {
    use super::{DirectoryType, ThemeDir, directory_matches_size, directory_size_distance};
    use std::collections::HashMap;

    fn theme_dir(size: usize, threshold: usize) -> ThemeDir {
        ThemeDir {
            scale: 1,
            size,
            max_size: size,
            min_size: size,
            threshold,
            dir_type: DirectoryType::Threshold,
            children: HashMap::new(),
        }
    }

    #[test]
    fn threshold_larger_than_size_does_not_underflow() {
        let dir = theme_dir(1, 2);

        let _ = directory_matches_size(&dir, 4, 1);
        let _ = directory_size_distance(&dir, 4, 1);
    }

    #[test]
    fn threshold_distance_uses_the_scaled_icon_size() {
        let dir = theme_dir(10, 2);

        // 30 is above 10 + 2, so the distance is 30 - 10, not 30 * 30 - 10
        assert_eq!(directory_size_distance(&dir, 30, 1), 20);
    }
}
