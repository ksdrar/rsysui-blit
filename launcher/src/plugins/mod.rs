pub mod applications;
pub mod custom_commands;
pub mod rink;
pub mod shell;
pub mod sinks;

use crate::icons::Icon;

#[derive(Clone)]
pub struct Match {
    pub score: MatchScore,
    pub group_name: String,
    pub result: MatchResult,
}

#[derive(Clone, Copy)]
pub enum MatchScore {
    Exact,
    Number(u32),
}

#[derive(Clone)]
pub enum MatchResult {
    Single(Entry),
    Multiple(Vec<Entry>),
}

#[derive(Clone, Copy)]
pub enum Entry {
    Single,
    Indexed(usize),
}

#[derive(Debug, Clone)]
pub enum ExecuteResult {
    Exit,
    Refresh,
    RefreshWith(String),
    None,
}

pub enum ComboKey {
    Ctrl(char),
}

/// what a plugin wants shown for one entry
pub struct Row {
    pub icon: Option<Icon>,
    pub label: String,
    /// reserve the icon slot and draw a dot when there is no icon
    pub icon_placeholder: bool,
    /// use the monospace family for this label
    pub monospace: bool,
}

pub trait Plugin: Send + Sync {
    fn init() -> Self
    where
        Self: Sized;

    fn get_matches(&mut self, query: &str) -> Vec<Match>;

    fn execute_entry(&mut self, entry: Entry) -> ExecuteResult;

    fn handle_entry_with_combo_key(&mut self, entry: Entry, combo_key: ComboKey) -> ExecuteResult;

    fn row(&self, entry: Entry, icon_scale: usize) -> Row;

    fn refresh(&mut self);
}
