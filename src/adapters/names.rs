//! How sources and verdicts are named in every output.

use crate::domain::ledger::{Ledger, SourceRow, Verdict};
use crate::domain::model::{Component, SourceId};
use crate::ports::{PluginCatalog, ReportMeta};

/// Name of a source, as typed on the command line and shown in every output.
pub fn source_name(source: &SourceId) -> String {
    match source {
        SourceId::Plugin(name) => name.clone(),
        SourceId::McpServer(name) => format!("{name} (MCP)"),
        SourceId::PersonalSkills => "personal skills".to_string(),
        SourceId::PersonalAgents => "personal agents".to_string(),
        SourceId::PersonalHooks => "personal hooks".to_string(),
        SourceId::UnattributedHooks => "unattributed hooks".to_string(),
        SourceId::BuiltIn => "Claude Code (built-in)".to_string(),
    }
}

/// `None` for sources that are not plugins.
pub fn installed(source: &SourceId, catalog: &dyn PluginCatalog) -> Option<bool> {
    match source {
        SourceId::Plugin(name) => Some(catalog.is_installed(name)),
        _ => None,
    }
}

pub fn source_kind(source: &SourceId) -> &'static str {
    match source {
        SourceId::Plugin(_) => "plugin",
        SourceId::McpServer(_) => "mcp_server",
        SourceId::PersonalSkills => "personal_skills",
        SourceId::PersonalAgents => "personal_agents",
        SourceId::PersonalHooks => "personal_hooks",
        SourceId::UnattributedHooks => "unattributed_hooks",
        SourceId::BuiltIn => "built_in",
    }
}

pub fn verdict_label(verdict: Verdict) -> &'static str {
    match verdict {
        Verdict::AlwaysOn => "always on",
        Verdict::NeverUsed => "never used",
        Verdict::RarelyUsed => "rarely used",
        Verdict::Used => "used",
    }
}

pub fn component_label(component: Component) -> &'static str {
    match component {
        Component::Hooks => "hooks",
        Component::Skills => "skills",
        Component::Mcp => "MCP",
        Component::Agents => "agents",
    }
}

/// Rows shown to the user: built-in context is hidden unless asked for.
pub fn visible_rows<'a>(ledger: &'a Ledger, meta: &ReportMeta) -> Vec<&'a SourceRow> {
    ledger
        .rows
        .iter()
        .filter(|r| meta.include_builtin || r.source != SourceId::BuiltIn)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn source_names() {
        assert_eq!(source_name(&SourceId::Plugin("alpha".into())), "alpha");
        assert_eq!(
            source_name(&SourceId::McpServer("figma".into())),
            "figma (MCP)"
        );
        assert_eq!(source_name(&SourceId::PersonalSkills), "personal skills");
        assert_eq!(source_name(&SourceId::PersonalAgents), "personal agents");
        assert_eq!(source_name(&SourceId::PersonalHooks), "personal hooks");
        assert_eq!(
            source_name(&SourceId::UnattributedHooks),
            "unattributed hooks"
        );
        assert_eq!(source_name(&SourceId::BuiltIn), "Claude Code (built-in)");
    }

    #[test]
    fn verdict_labels() {
        assert_eq!(verdict_label(Verdict::AlwaysOn), "always on");
        assert_eq!(verdict_label(Verdict::NeverUsed), "never used");
        assert_eq!(verdict_label(Verdict::RarelyUsed), "rarely used");
        assert_eq!(verdict_label(Verdict::Used), "used");
    }
}
