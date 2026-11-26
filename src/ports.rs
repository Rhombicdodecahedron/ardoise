use std::collections::BTreeSet;
use std::io::Write;
use std::path::{Path, PathBuf};

use crate::domain::ledger::{Ledger, SourceRow};
use crate::domain::model::Session;

#[derive(Clone, Debug, Default)]
pub struct Period {
    pub since_unix: Option<i64>,
    pub project: Option<PathBuf>,
}

#[derive(Clone, Debug, Default)]
pub struct ReadStats {
    pub versions: BTreeSet<String>,
}

pub trait SessionSource {
    fn sessions(&self, period: &Period) -> anyhow::Result<(Vec<Session>, ReadStats)>;
}

pub trait PluginCatalog {
    fn is_installed(&self, plugin: &str) -> bool;
    /// Plugin owning a hook, given the `command` label recorded in the transcript.
    fn plugin_for_hook_command(&self, command: &str) -> Option<String>;
    /// Plugin that most likely injected `text` on `event`, when no command was recorded.
    fn plugin_for_hook_text(&self, event: &str, text: &str, session_cwd: &Path) -> Option<String>;
    /// Whether the user's own or the project's settings declare this hook command.
    fn is_personal_hook_command(&self, command: &str, session_cwd: &Path) -> bool;
    fn is_personal_skill(&self, name: &str, session_cwd: &Path) -> bool;
    fn is_personal_agent(&self, name: &str, session_cwd: &Path) -> bool;
}

#[derive(Clone, Debug, Default)]
pub struct ReportMeta {
    pub period_label: String,
    pub versions: BTreeSet<String>,
    pub include_builtin: bool,
}

pub trait Reporter {
    fn summary(
        &self,
        ledger: &Ledger,
        meta: &ReportMeta,
        catalog: &dyn PluginCatalog,
        out: &mut dyn Write,
    ) -> anyhow::Result<()>;

    fn detail(
        &self,
        ledger: &Ledger,
        row: &SourceRow,
        meta: &ReportMeta,
        catalog: &dyn PluginCatalog,
        out: &mut dyn Write,
    ) -> anyhow::Result<()>;
}
