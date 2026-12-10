use std::{path::PathBuf, sync::LazyLock};

use common::settings::{Colors, get_colors, get_doc};
use saphyr::Yaml;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct IconMatch {
    pub icon_name: Option<String>,
    pub app_name: Option<String>,
    pub binary_name: Option<String>,
}

impl IconMatch {
    pub fn matches(
        &self,
        icon_name: Option<&str>,
        app_name: Option<&str>,
        binary_name: Option<&str>,
    ) -> bool {
        self.icon_name
            .as_deref()
            .is_none_or(|value| Some(value) == icon_name)
            && self
                .app_name
                .as_deref()
                .is_none_or(|value| Some(value) == app_name)
            && self
                .binary_name
                .as_deref()
                .is_none_or(|value| Some(value) == binary_name)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct IconRule {
    pub icon: String,
    pub matches: Vec<IconMatch>,
}

impl IconRule {
    pub fn matches(
        &self,
        icon_name: Option<&str>,
        app_name: Option<&str>,
        binary_name: Option<&str>,
    ) -> bool {
        self.matches
            .iter()
            .any(|entry| entry.matches(icon_name, app_name, binary_name))
    }
}

/// expands a leading `~` to $HOME; absolute paths are used as-is
pub fn expand_path(path: &str) -> PathBuf {
    if let Some(rest) = path.strip_prefix("~/") {
        match std::env::var("HOME") {
            Ok(home) => PathBuf::from(home).join(rest),
            Err(_) => PathBuf::from(path),
        }
    } else if path == "~" {
        match std::env::var("HOME") {
            Ok(home) => PathBuf::from(home),
            Err(_) => PathBuf::from(path),
        }
    } else {
        PathBuf::from(path)
    }
}

pub struct Settings {
    pub colors: Colors,
    pub icons: Vec<IconRule>,
    pub icon_theme: String,
}

pub static SETTINGS: LazyLock<Settings> = LazyLock::new(|| {
    let mut colors = Colors::default();
    let mut icons = Vec::new();
    let mut icon_theme = "hicolor".to_string();

    if let Some(doc) = get_doc() {
        get_colors(&doc, &mut colors);
        icons = parse_icons(&doc);

        if let Some(theme) = doc
            .as_mapping_get("strata")
            .and_then(|strata| strata.as_mapping_get("icon_theme"))
            .and_then(Yaml::as_str)
            .filter(|theme| !theme.is_empty())
        {
            icon_theme = theme.to_string();
        }
    }

    Settings {
        colors,
        icons,
        icon_theme,
    }
});

fn parse_icons(doc: &Yaml) -> Vec<IconRule> {
    let Some(strata) = doc.as_mapping_get("strata") else {
        return Vec::new();
    };
    let Some(entries) = strata
        .as_mapping_get("icons")
        .and_then(|icons| icons.as_vec())
    else {
        return Vec::new();
    };

    let mut rules = Vec::new();

    for entry in entries {
        let Some(icon) = entry
            .as_mapping_get("icon")
            .and_then(Yaml::as_str)
            .filter(|icon| !icon.is_empty())
        else {
            continue;
        };

        let Some(match_entries) = entry
            .as_mapping_get("match")
            .and_then(|matching| matching.as_vec())
        else {
            continue;
        };

        let mut matches = Vec::new();

        for matching in match_entries {
            let field = |key: &str| {
                matching
                    .as_mapping_get(key)
                    .and_then(Yaml::as_str)
                    .map(str::to_string)
            };
            let (icon_name, app_name, binary_name) =
                (field("icon_name"), field("app_name"), field("binary_name"));

            if icon_name.is_none() && app_name.is_none() && binary_name.is_none() {
                continue;
            }

            matches.push(IconMatch {
                icon_name,
                app_name,
                binary_name,
            });
        }

        if matches.is_empty() {
            continue;
        }

        rules.push(IconRule {
            icon: icon.to_string(),
            matches,
        });
    }

    rules
}

#[cfg(test)]
mod tests {
    use saphyr::LoadableYamlNode as _;

    use super::*;

    fn parse(yaml: &str) -> Vec<IconRule> {
        let doc = Yaml::load_from_str(yaml)
            .unwrap()
            .into_iter()
            .next()
            .expect("one document");
        parse_icons(&doc)
    }

    #[test]
    fn no_strata_section() {
        assert!(parse("colors:\n  accent: \"#000000\"\n").is_empty());
    }

    #[test]
    fn empty_icons_list() {
        assert!(parse("strata:\n  icons: []\n").is_empty());
    }

    #[test]
    fn entry_without_path_is_skipped() {
        let rules = parse("strata:\n  icons:\n    - match:\n        - binary_name: \"firefox\"\n");
        assert!(rules.is_empty());
    }

    #[test]
    fn entry_with_empty_match_list_is_skipped() {
        let rules = parse(
            "strata:\n  icons:\n    - icon: \"/tmp/a.png\"\n    - icon: \"/tmp/b.png\"\n      match: []\n    - icon: \"/tmp/c.png\"\n      match:\n        - {}\n",
        );
        assert!(rules.is_empty());
    }

    #[test]
    fn partial_fields_and_order() {
        let rules = parse(
            "strata:\n  icons:\n    - icon: \"/tmp/a.png\"\n      match:\n        - binary_name: \"rust_music\"\n    - icon: \"/tmp/b.png\"\n      match:\n        - icon_name: \"firefox\"\n          app_name: \"AudioStream\"\n",
        );
        assert_eq!(rules.len(), 2);
        assert_eq!(rules[0].icon, "/tmp/a.png");
        assert_eq!(rules[0].matches.len(), 1);
        assert_eq!(
            rules[0].matches[0].binary_name.as_deref(),
            Some("rust_music")
        );
        assert_eq!(rules[0].matches[0].icon_name, None);
        assert_eq!(rules[1].matches[0].icon_name.as_deref(), Some("firefox"));
        assert_eq!(rules[1].matches[0].app_name.as_deref(), Some("AudioStream"));
    }

    #[test]
    fn match_entry_requires_all_specified_fields() {
        let entry = IconMatch {
            icon_name: Some("firefox".into()),
            app_name: Some("AudioStream".into()),
            binary_name: None,
        };
        assert!(entry.matches(Some("firefox"), Some("AudioStream"), Some("anything")));
        assert!(!entry.matches(Some("firefox"), Some("Other"), None));
        assert!(!entry.matches(None, Some("AudioStream"), None));
    }

    #[test]
    fn rule_matches_when_any_entry_matches() {
        let rule = IconRule {
            icon: "/tmp/a.png".into(),
            matches: vec![
                IconMatch {
                    icon_name: None,
                    app_name: None,
                    binary_name: Some("rust_music".into()),
                },
                IconMatch {
                    icon_name: Some("firefox".into()),
                    app_name: Some("AudioStream".into()),
                    binary_name: None,
                },
            ],
        };
        assert!(rule.matches(Some("anything"), Some("whatever"), Some("rust_music")));
        assert!(rule.matches(Some("firefox"), Some("AudioStream"), Some("other")));
        assert!(!rule.matches(Some("firefox"), Some("Other"), Some("other")));
    }
}
