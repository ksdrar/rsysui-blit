use std::{
    collections::{HashMap, HashSet},
    path::{Path, PathBuf},
    sync::{Arc, LazyLock, Mutex, OnceLock},
};

mod decode;

pub use decode::decode;

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Icon {
    Png(String),
    Svg(String),
}

#[derive(Clone, Copy, Debug)]
enum DirKind {
    Fixed,
    Scalable,
    Threshold,
}

/// one icon directory from an `index.theme`, without scanning its files
#[derive(Clone, Debug)]
struct DirMeta {
    path: PathBuf,
    size: usize,
    scale: usize,
    min_size: usize,
    max_size: usize,
    threshold: usize,
    kind: DirKind,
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

#[derive(Default)]
struct ThemeCtx {
    memo: HashMap<String, Vec<DirMeta>>,
    visiting: HashSet<String>,
}

struct IconTheme {
    dirs: Vec<DirMeta>,
    cache: Mutex<HashMap<String, HashMap<SizeKey, Option<Arc<Icon>>>>>,
}

static THEME: OnceLock<IconTheme> = OnceLock::new();

type SizeKey = (usize, usize);

/// resolves the theme directories for `theme` (falling back to hicolor) and
/// parses the theme indexes now instead of on the first lookup
pub fn init(theme: &str) {
    _ = THEME.set(IconTheme::new(theme));
}

fn theme() -> &'static IconTheme {
    THEME.get_or_init(|| IconTheme::new("hicolor"))
}

impl IconTheme {
    fn new(theme: &str) -> Self {
        let mut ctx = ThemeCtx::default();

        let mut dirs = resolve_theme(theme, &mut ctx);

        if dirs.is_empty() && theme != "hicolor" {
            dirs = resolve_theme("hicolor", &mut ctx);
        }

        Self {
            dirs,
            cache: Mutex::new(HashMap::new()),
        }
    }

    fn find(&self, icon: &str, size: usize, scale: usize) -> Option<Arc<Icon>> {
        if let Some(cached) = self
            .cache
            .lock()
            .unwrap()
            .get(icon)
            .and_then(|sizes| sizes.get(&(size, scale)))
        {
            return cached.clone();
        }

        // exact size and scale first, then the closest directory
        let mut candidates: Vec<(bool, usize, &DirMeta)> = self
            .dirs
            .iter()
            .map(|dir| {
                let distance = if directory_matches_size(dir, size, scale) {
                    0
                } else {
                    directory_size_distance(dir, size, scale)
                };

                (dir.scale != scale, distance, dir)
            })
            .collect();

        candidates.sort_by_key(|(scale_mismatch, distance, _)| (*scale_mismatch, *distance));

        let result = candidates
            .into_iter()
            .find_map(|(_, _, dir)| probe_dir(&dir.path, icon))
            .or_else(|| {
                XDG_DATA_DIRS
                    .iter()
                    .find_map(|root| probe_dir(Path::new(root), icon))
            })
            .map(Arc::new);

        self.cache
            .lock()
            .unwrap()
            .entry(icon.to_string())
            .or_default()
            .insert((size, scale), result.clone());

        result
    }
}

pub fn find(icon: &str, size: usize, scale: usize) -> Option<Arc<Icon>> {
    theme().find(icon, size, scale)
}
fn probe_dir(dir: &Path, name: &str) -> Option<Icon> {
    for (extension, svg) in [("svg", true), ("png", false)] {
        let path = dir.join(format!("{name}.{extension}"));

        if path.is_file() {
            let path = path.to_str()?.to_string();

            return Some(if svg {
                Icon::Svg(path)
            } else {
                Icon::Png(path)
            });
        }
    }

    None
}

fn resolve_theme(name: &str, ctx: &mut ThemeCtx) -> Vec<DirMeta> {
    if let Some(cached) = ctx.memo.get(name) {
        return cached.clone();
    }

    // a cycle in Inherits would otherwise recurse forever
    if !ctx.visiting.insert(name.to_string()) {
        return Vec::new();
    }

    let mut dirs = Vec::new();
    let mut parents: Vec<String> = Vec::new();

    for root in XDG_DATA_DIRS.iter() {
        let theme_path = Path::new(root).join(name);

        let Ok(index) = std::fs::read_to_string(theme_path.join("index.theme")) else {
            continue;
        };

        parse_index(&index, &theme_path, &mut dirs, &mut parents);
    }

    if name != "hicolor" && !parents.iter().any(|parent| parent == "hicolor") {
        parents.push("hicolor".to_string());
    }

    for parent in parents {
        dirs.extend(resolve_theme(&parent, ctx));
    }

    ctx.visiting.remove(name);
    ctx.memo.insert(name.to_string(), dirs.clone());

    dirs
}

fn heading(line: &str) -> Option<&str> {
    line.strip_prefix('[')?.strip_suffix(']')
}

fn parse_index(index: &str, theme_path: &Path, dirs: &mut Vec<DirMeta>, parents: &mut Vec<String>) {
    let mut listed: HashSet<String> = HashSet::new();
    let mut listed_order: Vec<String> = Vec::new();
    let mut section: Option<&str> = None;

    for line in index.lines().map(str::trim) {
        if let Some(name) = heading(line) {
            section = Some(name);
            continue;
        }

        let Some((key, value)) = line.split_once('=').map(|(k, v)| (k.trim(), v.trim())) else {
            continue;
        };

        if section != Some("Icon Theme") {
            continue;
        }

        match key {
            "Inherits" => {
                for parent in value.split(',') {
                    let parent = parent.trim();

                    if !parent.is_empty() && !parents.iter().any(|known| known == parent) {
                        parents.push(parent.to_string());
                    }
                }
            }
            "Directories" => {
                for dir in value.split(',') {
                    let dir = dir.trim();

                    if !dir.is_empty() && listed.insert(dir.to_string()) {
                        listed_order.push(dir.to_string());
                    }
                }
            }
            _ => {}
        }
    }

    if listed_order.is_empty() {
        return;
    }

    let mut builders: HashMap<String, DirMeta> = HashMap::new();
    let mut current: Option<&str> = None;

    for line in index.lines().map(str::trim) {
        if let Some(name) = heading(line) {
            current = Some(name);

            if listed.contains(name) {
                builders.entry(name.to_string()).or_insert_with(|| DirMeta {
                    path: theme_path.join(name),
                    size: 0,
                    scale: 1,
                    min_size: 0,
                    max_size: 0,
                    threshold: 2,
                    kind: DirKind::Threshold,
                });
            }

            continue;
        }

        let Some((key, value)) = line.split_once('=').map(|(k, v)| (k.trim(), v.trim())) else {
            continue;
        };

        let Some(dir) = current.and_then(|name| builders.get_mut(name)) else {
            continue;
        };

        match key {
            "Size" => dir.size = value.parse().unwrap_or_default(),
            "Scale" => dir.scale = value.parse().unwrap_or(1),
            "MinSize" => dir.min_size = value.parse().unwrap_or_default(),
            "MaxSize" => dir.max_size = value.parse().unwrap_or_default(),
            "Threshold" => dir.threshold = value.parse().unwrap_or(2),
            "Type" => {
                dir.kind = match value {
                    "Fixed" => DirKind::Fixed,
                    "Scalable" => DirKind::Scalable,
                    _ => DirKind::Threshold,
                }
            }
            _ => {}
        }
    }

    for name in listed_order {
        let Some(mut dir) = builders.remove(&name) else {
            continue;
        };

        if dir.size == 0 || !dir.path.is_dir() {
            continue;
        }

        if dir.min_size == 0 {
            dir.min_size = dir.size;
        }

        if dir.max_size == 0 {
            dir.max_size = dir.size;
        }

        dirs.push(dir);
    }
}

fn directory_matches_size(dir: &DirMeta, icon_size: usize, icon_scale: usize) -> bool {
    if dir.scale != icon_scale {
        return false;
    }

    match dir.kind {
        DirKind::Fixed => dir.size == icon_size,
        DirKind::Scalable => dir.min_size <= icon_size && icon_size <= dir.max_size,
        DirKind::Threshold => {
            dir.size.saturating_sub(dir.threshold) <= icon_size
                && icon_size <= dir.size.saturating_add(dir.threshold)
        }
    }
}

fn directory_size_distance(dir: &DirMeta, icon_size: usize, icon_scale: usize) -> usize {
    match dir.kind {
        DirKind::Fixed => {
            (((dir.size * dir.scale) as f64) - ((icon_size * icon_scale) as f64)).abs() as usize
        }
        DirKind::Scalable => {
            if icon_size * icon_scale < dir.min_size * dir.scale {
                dir.min_size * dir.scale - icon_size * icon_scale
            } else {
                (icon_size * icon_scale).saturating_sub(dir.max_size * dir.scale)
            }
        }
        DirKind::Threshold => {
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

pub fn icon_from_path(path: &Path) -> Option<Arc<Icon>> {
    icon_type_from_path(path).0.map(Arc::new)
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use super::{DirKind, DirMeta, directory_matches_size, directory_size_distance};

    fn theme_dir(size: usize, threshold: usize) -> DirMeta {
        DirMeta {
            path: PathBuf::new(),
            size,
            scale: 1,
            min_size: size,
            max_size: size,
            threshold,
            kind: DirKind::Threshold,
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
