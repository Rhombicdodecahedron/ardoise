//! Maps names found in transcripts to the source they belong to.

use std::path::Path;

use crate::domain::model::SourceId;
use crate::ports::PluginCatalog;

const PLUGIN_TOOL_PREFIX: &str = "mcp__plugin_";
const MCP_TOOL_PREFIX: &str = "mcp__";

/// `plugin:skill` belongs to the plugin; a bare name is personal or built in.
pub fn source_for_skill(name: &str, cwd: &Path, catalog: &dyn PluginCatalog) -> SourceId {
    match name.split_once(':') {
        Some((plugin, _)) => SourceId::Plugin(plugin.to_string()),
        None if catalog.is_personal_skill(name, cwd) => SourceId::PersonalSkills,
        None => SourceId::BuiltIn,
    }
}

/// `None` when the tool is not an MCP tool.
pub fn source_for_tool(name: &str, catalog: &dyn PluginCatalog) -> Option<SourceId> {
    if let Some(rest) = name.strip_prefix(PLUGIN_TOOL_PREFIX) {
        // `<plugin>_<server>__<tool>`: plugin and server names may both contain `_`,
        // so prefer the longest prefix that is an installed plugin.
        let scope = rest.split("__").next().unwrap_or(rest);
        let cuts: Vec<usize> = scope.match_indices('_').map(|(i, _)| i).collect();
        let installed = cuts
            .iter()
            .rev()
            .map(|&i| &scope[..i])
            .find(|p| catalog.is_installed(p));
        let plugin = installed
            .or_else(|| cuts.first().map(|&i| &scope[..i]))
            .unwrap_or(scope);
        return Some(SourceId::Plugin(plugin.to_string()));
    }
    let rest = name.strip_prefix(MCP_TOOL_PREFIX)?;
    let server = rest.split("__").next().unwrap_or(rest);
    Some(SourceId::McpServer(server.to_string()))
}

/// Server names as listed in MCP instructions: `plugin:<plugin>:<server>` or a plain name.
pub fn source_for_mcp_server(name: &str) -> SourceId {
    match name
        .strip_prefix("plugin:")
        .and_then(|rest| rest.split(':').next())
    {
        Some(plugin) => SourceId::Plugin(plugin.to_string()),
        None => {
            // Tool names spell the server with `_` for anything else than letters,
            // digits, `_` and `-`; do the same so both land on one source.
            let keep = |c: char| c.is_ascii_alphanumeric() || c == '_' || c == '-';
            SourceId::McpServer(
                name.chars()
                    .map(|c| if keep(c) { c } else { '_' })
                    .collect(),
            )
        }
    }
}

pub fn source_for_agent(
    agent_type: &str,
    builtin: &[String],
    cwd: &Path,
    catalog: &dyn PluginCatalog,
) -> SourceId {
    if builtin.iter().any(|b| b == agent_type) {
        return SourceId::BuiltIn;
    }
    match agent_type.split_once(':') {
        Some((plugin, _)) => SourceId::Plugin(plugin.to_string()),
        None if catalog.is_personal_agent(agent_type, cwd) => SourceId::PersonalAgents,
        None => SourceId::BuiltIn,
    }
}

/// A command that is neither a plugin's nor declared in the user's settings stays unattributed.
pub fn source_for_hook_command(command: &str, cwd: &Path, catalog: &dyn PluginCatalog) -> SourceId {
    match catalog.plugin_for_hook_command(command) {
        Some(plugin) => SourceId::Plugin(plugin),
        None if catalog.is_personal_hook_command(command, cwd) => SourceId::PersonalHooks,
        None => SourceId::UnattributedHooks,
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// Catalog double: fixed plugin list, one personal skill and agent, scripted hook owners.
    #[derive(Default)]
    pub(crate) struct FakeCatalog {
        pub installed: Vec<&'static str>,
        pub hook_commands: Vec<(&'static str, &'static str)>,
        pub hook_texts: Vec<(&'static str, &'static str)>,
        pub personal_hook_commands: Vec<&'static str>,
    }

    impl PluginCatalog for FakeCatalog {
        fn is_installed(&self, plugin: &str) -> bool {
            self.installed.contains(&plugin)
        }
        fn plugin_for_hook_command(&self, command: &str) -> Option<String> {
            self.hook_commands
                .iter()
                .find(|(c, _)| *c == command)
                .map(|(_, p)| p.to_string())
        }
        fn is_personal_hook_command(&self, command: &str, _cwd: &Path) -> bool {
            self.personal_hook_commands.contains(&command)
        }
        fn plugin_for_hook_text(&self, _event: &str, text: &str, _cwd: &Path) -> Option<String> {
            self.hook_texts
                .iter()
                .find(|(t, _)| text.starts_with(t))
                .map(|(_, p)| p.to_string())
        }
        fn is_personal_skill(&self, name: &str, _cwd: &Path) -> bool {
            name == "mine"
        }
        fn is_personal_agent(&self, name: &str, _cwd: &Path) -> bool {
            name == "helper"
        }
    }

    fn catalog() -> FakeCatalog {
        FakeCatalog {
            installed: vec!["alpha", "claude-mem", "my_plugin"],
            ..Default::default()
        }
    }

    fn plugin(name: &str) -> SourceId {
        SourceId::Plugin(name.into())
    }

    #[test]
    fn prefixed_skill_belongs_to_plugin() {
        assert_eq!(
            source_for_skill("alpha:one", Path::new("/w"), &catalog()),
            plugin("alpha")
        );
    }

    #[test]
    fn unprefixed_skill_is_personal_when_catalog_knows_it() {
        assert_eq!(
            source_for_skill("mine", Path::new("/w"), &catalog()),
            SourceId::PersonalSkills
        );
    }

    #[test]
    fn unprefixed_unknown_skill_is_builtin() {
        assert_eq!(
            source_for_skill("dataviz", Path::new("/w"), &catalog()),
            SourceId::BuiltIn
        );
    }

    #[test]
    fn plugin_mcp_tool_belongs_to_plugin() {
        let source = source_for_tool("mcp__plugin_claude-mem_mcp-search__search", &catalog());
        assert_eq!(source, Some(plugin("claude-mem")));
    }

    #[test]
    fn plugin_name_with_underscore_resolved_against_catalog() {
        let source = source_for_tool("mcp__plugin_my_plugin_server__run", &catalog());
        assert_eq!(source, Some(plugin("my_plugin")));
    }

    #[test]
    fn uninstalled_plugin_tool_uses_first_segment() {
        let source = source_for_tool("mcp__plugin_gone_server__run", &catalog());
        assert_eq!(source, Some(plugin("gone")));
    }

    #[test]
    fn other_mcp_tool_belongs_to_its_server() {
        let source = source_for_tool("mcp__claude_ai_Figma__get_screenshot", &catalog());
        assert_eq!(source, Some(SourceId::McpServer("claude_ai_Figma".into())));
    }

    #[test]
    fn non_mcp_tool_has_no_source() {
        assert_eq!(source_for_tool("Bash", &catalog()), None);
    }

    #[test]
    fn mcp_server_names() {
        assert_eq!(
            source_for_mcp_server("plugin:claude-mem:mcp-search"),
            plugin("claude-mem")
        );
        // Same identity as the server part of its tool names (`mcp__claude_ai_Figma__…`).
        assert_eq!(
            source_for_mcp_server("claude.ai Figma"),
            SourceId::McpServer("claude_ai_Figma".into())
        );
    }

    #[test]
    fn agents() {
        let builtin = vec!["Explore".to_string()];
        let cwd = Path::new("/w");
        let c = catalog();
        assert_eq!(
            source_for_agent("alpha:reviewer", &builtin, cwd, &c),
            plugin("alpha")
        );
        assert_eq!(
            source_for_agent("Explore", &builtin, cwd, &c),
            SourceId::BuiltIn
        );
        assert_eq!(
            source_for_agent("helper", &builtin, cwd, &c),
            SourceId::PersonalAgents
        );
        assert_eq!(
            source_for_agent("unknown", &builtin, cwd, &c),
            SourceId::BuiltIn
        );
    }

    #[test]
    fn hook_commands() {
        let c = FakeCatalog {
            hook_commands: vec![("run.sh", "alpha")],
            personal_hook_commands: vec!["mine.sh"],
            ..Default::default()
        };
        let cwd = Path::new("/w");
        assert_eq!(source_for_hook_command("run.sh", cwd, &c), plugin("alpha"));
        assert_eq!(
            source_for_hook_command("mine.sh", cwd, &c),
            SourceId::PersonalHooks
        );
        assert_eq!(
            source_for_hook_command("who.sh", cwd, &c),
            SourceId::UnattributedHooks
        );
    }
}
