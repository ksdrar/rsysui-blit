pub mod applications;
pub mod custom_commands;
pub mod rink;
pub mod shell;
pub mod sinks;

use std::sync::Arc;

use common::icons::Icon;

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

pub struct Row {
    pub icon: Option<Arc<Icon>>,
    pub char_icon: Option<String>,
    pub icon_placeholder: bool,
    pub label: String,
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
