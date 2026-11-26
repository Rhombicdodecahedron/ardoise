use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};

use serde_json::Value;

use crate::ports::PluginCatalog;

const PLUGIN_ROOT_VAR: &str = "${CLAUDE_PLUGIN_ROOT}";
/// Leading characters of an injected text looked up in a plugin's hook scripts.
const TEXT_PROBE_CHARS: usize = 16;
const MAX_SCRIPT_BYTES: u64 = 256 * 1024;

struct HookDecl {
    event: String,
    /// Every form under which the transcript may record this hook.
    labels: BTreeSet<String>,
}

struct Plugin {
    name: String,
    install_path: PathBuf,
    hooks: Vec<HookDecl>,
}

/// Reads plugins, their hooks and personal skills/agents from a Claude home directory.
pub struct FsPluginCatalog {
    claude_home: PathBuf,
    plugins: Vec<Plugin>,
    personal_hook_events: BTreeSet<String>,
}

fn read_json(path: &Path) -> Option<Value> {
    serde_json::from_str(&fs::read_to_string(path).ok()?).ok()
}

/// Walks a `{"<Event>": [{"hooks": [{command, args, statusMessage}]}]}` object.
fn hook_decls(hooks: &Value, install_path: Option<&Path>) -> Vec<HookDecl> {
    let mut decls = Vec::new();
    let Some(events) = hooks.as_object() else { return decls };
    for (event, groups) in events {
        for group in groups.as_array().into_iter().flatten() {
            for hook in group.get("hooks").and_then(Value::as_array).into_iter().flatten() {
                let mut labels = BTreeSet::new();
                if let Some(command) = hook.get("command").and_then(Value::as_str) {
                    let args: Vec<&str> = hook
                        .get("args")
                        .and_then(Value::as_array)
                        .into_iter()
                        .flatten()
                        .filter_map(Value::as_str)
                        .collect();
                    let mut full = command.to_string();
                    for arg in args {
                        full.push(' ');
                        full.push_str(arg);
                    }
                    if let Some(root) = install_path {
                        labels.insert(full.replace(PLUGIN_ROOT_VAR, &root.to_string_lossy()));
                    }
                    labels.insert(full);
                }
                if let Some(status) = hook.get("statusMessage").and_then(Value::as_str) {
                    labels.insert(status.to_string());
                }
                decls.push(HookDecl { event: event.clone(), labels });
            }
        }
    }
    decls
}

impl FsPluginCatalog {
    /// Never fails on a missing or unreadable file: the catalog is just emptier.
    pub fn load(claude_home: &Path) -> anyhow::Result<Self> {
        let mut plugins = Vec::new();
        let installed = read_json(&claude_home.join("plugins").join("installed_plugins.json"));
        let entries = installed.as_ref().and_then(|v| v.get("plugins")).and_then(Value::as_object);
        for (id, installs) in entries.into_iter().flatten() {
            let name = id.split('@').next().unwrap_or(id).to_string();
            let install_path = installs
                .as_array()
                .and_then(|list| list.iter().rev().find_map(|i| i.get("installPath")?.as_str()))
                .map(PathBuf::from);
            let mut hooks = Vec::new();
            if let Some(root) = &install_path {
                let manifests = [
                    read_json(&root.join("hooks").join("hooks.json")),
                    read_json(&root.join(".claude-plugin").join("plugin.json")),
                ];
                for manifest in manifests.iter().flatten() {
                    if let Some(declared) = manifest.get("hooks") {
                        hooks.extend(hook_decls(declared, Some(root)));
                    }
                }
            }
            plugins.push(Plugin { name, install_path: install_path.unwrap_or_default(), hooks });
        }

        // Plugins synced from the account: `plugins/synced/<account>/<plugin>/`.
        let synced = claude_home.join("plugins").join("synced");
        for account in fs::read_dir(synced).into_iter().flatten().flatten() {
            for plugin in fs::read_dir(account.path()).into_iter().flatten().flatten() {
                let name = plugin.file_name().to_string_lossy().into_owned();
                if plugin.path().is_dir() && !plugins.iter().any(|p: &Plugin| p.name == name) {
                    plugins.push(Plugin { name, install_path: plugin.path(), hooks: Vec::new() });
                }
            }
        }

        let personal_hook_events = read_json(&claude_home.join("settings.json"))
            .and_then(|settings| settings.get("hooks").map(|h| hook_decls(h, None)))
            .unwrap_or_default()
            .into_iter()
            .map(|decl| decl.event)
            .collect();

        Ok(Self { claude_home: claude_home.to_path_buf(), plugins, personal_hook_events })
    }

    fn script_mentions(plugin: &Plugin, probe: &str) -> bool {
        let Ok(entries) = fs::read_dir(plugin.install_path.join("hooks")) else { return false };
        entries.flatten().any(|entry| {
            let small = entry.metadata().map(|m| m.is_file() && m.len() <= MAX_SCRIPT_BYTES);
            small.unwrap_or(false)
                && fs::read(entry.path())
                    .map(|bytes| String::from_utf8_lossy(&bytes).contains(probe))
                    .unwrap_or(false)
        })
    }
}

fn only<T>(mut found: Vec<T>) -> Option<T> {
    if found.len() == 1 { found.pop() } else { None }
}

impl PluginCatalog for FsPluginCatalog {
    fn is_installed(&self, plugin: &str) -> bool {
        self.plugins.iter().any(|p| p.name == plugin)
    }

    fn plugin_for_hook_command(&self, command: &str) -> Option<String> {
        let owners: BTreeSet<&str> = self
            .plugins
            .iter()
            .filter(|p| p.hooks.iter().any(|h| h.labels.contains(command)))
            .map(|p| p.name.as_str())
            .collect();
        only(owners.into_iter().collect()).map(str::to_string)
    }

    fn plugin_for_hook_text(&self, event: &str, text: &str) -> Option<String> {
        let declaring: Vec<&Plugin> =
            self.plugins.iter().filter(|p| p.hooks.iter().any(|h| h.event == event)).collect();

        let probe: String = text.trim().chars().take(TEXT_PROBE_CHARS).collect();
        if probe.chars().count() == TEXT_PROBE_CHARS {
            let mentioning: Vec<&&Plugin> =
                declaring.iter().filter(|p| Self::script_mentions(p, &probe)).collect();
            if let Some(plugin) = only(mentioning) {
                return Some(plugin.name.clone());
            }
        }
        if self.personal_hook_events.contains(event) {
            return None;
        }
        only(declaring).map(|p| p.name.clone())
    }

    fn is_personal_skill(&self, name: &str, session_cwd: &Path) -> bool {
        self.claude_home.join("skills").join(name).is_dir()
            || session_cwd.join(".claude").join("skills").join(name).is_dir()
    }

    fn is_personal_agent(&self, name: &str, session_cwd: &Path) -> bool {
        let file = format!("{name}.md");
        self.claude_home.join("agents").join(&file).is_file()
            || session_cwd.join(".claude").join("agents").join(&file).is_file()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    use serde_json::json;
    use tempfile::TempDir;

    /// Builds a fake `~/.claude` with plugins `alpha`, `beta`, `gamma`.
    fn claude_home() -> TempDir {
        let home = TempDir::new().unwrap();
        let root = home.path();
        let path_of = |name: &str| root.join("plugins/cache/market").join(name).join("1.0.0");

        let alpha = path_of("alpha");
        fs::create_dir_all(alpha.join("hooks")).unwrap();
        fs::write(
            alpha.join("hooks/hooks.json"),
            json!({"hooks": {
                "SessionStart": [{"matcher": "startup", "hooks": [
                    {"type": "command", "command": "\"${CLAUDE_PLUGIN_ROOT}/hooks/run.sh\" start"}
                ]}],
                "UserPromptSubmit": [{"hooks": [
                    {"type": "command", "command": "alpha-cli", "args": ["hook", "prompt"]}
                ]}]
            }})
            .to_string(),
        )
        .unwrap();
        fs::write(alpha.join("hooks/run.sh"), "echo 'ALPHA MODE ACTIVE for this prompt'").unwrap();

        let beta = path_of("beta");
        fs::create_dir_all(beta.join(".claude-plugin")).unwrap();
        fs::write(
            beta.join(".claude-plugin/plugin.json"),
            json!({"name": "beta", "hooks": {
                "UserPromptSubmit": [{"hooks": [
                    {"type": "command", "command": "node track.js", "statusMessage": "Tracking beta..."}
                ]}],
                "Stop": [{"hooks": [{"type": "command", "command": "beta-stop"}]}]
            }})
            .to_string(),
        )
        .unwrap();

        let gamma = path_of("gamma");
        fs::create_dir_all(&gamma).unwrap();

        fs::write(
            root.join("plugins/installed_plugins.json"),
            json!({"version": 2, "plugins": {
                "alpha@market": [{"installPath": alpha}],
                "beta@market": [{"installPath": beta}],
                "gamma@market": [{"installPath": gamma}]
            }})
            .to_string(),
        )
        .unwrap();

        fs::create_dir_all(root.join("skills/mine")).unwrap();
        fs::create_dir_all(root.join("agents")).unwrap();
        fs::write(root.join("agents/helper.md"), "agent").unwrap();
        home
    }

    fn catalog(home: &TempDir) -> FsPluginCatalog {
        FsPluginCatalog::load(home.path()).unwrap()
    }

    #[test]
    fn installed_plugins_listed() {
        let home = claude_home();
        let c = catalog(&home);
        assert!(c.is_installed("alpha"));
        assert!(c.is_installed("gamma"));
        assert!(!c.is_installed("delta"));
    }

    #[test]
    fn plugins_synced_from_the_account_count_as_installed() {
        let home = claude_home();
        fs::create_dir_all(home.path().join("plugins/synced/acct-1/delta/skills")).unwrap();
        fs::write(home.path().join("plugins/synced/acct-1/manifest.json"), "{}").unwrap();
        let c = catalog(&home);
        assert!(c.is_installed("delta"));
        assert!(!c.is_installed("manifest.json"));
    }

    #[test]
    fn hook_command_with_variable_matches() {
        let home = claude_home();
        let found = catalog(&home)
            .plugin_for_hook_command("\"${CLAUDE_PLUGIN_ROOT}/hooks/run.sh\" start");
        assert_eq!(found.as_deref(), Some("alpha"));
    }

    #[test]
    fn hook_command_expanded_matches() {
        let home = claude_home();
        let install = home.path().join("plugins/cache/market/alpha/1.0.0");
        let recorded = format!("\"{}/hooks/run.sh\" start", install.display());
        assert_eq!(catalog(&home).plugin_for_hook_command(&recorded).as_deref(), Some("alpha"));
    }

    #[test]
    fn hook_command_with_args_matches() {
        let home = claude_home();
        let found = catalog(&home).plugin_for_hook_command("alpha-cli hook prompt");
        assert_eq!(found.as_deref(), Some("alpha"));
    }

    #[test]
    fn status_message_matches_hook_declared_in_plugin_json() {
        let home = claude_home();
        let found = catalog(&home).plugin_for_hook_command("Tracking beta...");
        assert_eq!(found.as_deref(), Some("beta"));
    }

    #[test]
    fn unknown_command_is_none() {
        let home = claude_home();
        assert_eq!(catalog(&home).plugin_for_hook_command("my-own-script.sh"), None);
    }

    #[test]
    fn hook_text_found_in_plugin_script() {
        let home = claude_home();
        let found = catalog(&home)
            .plugin_for_hook_text("UserPromptSubmit", "ALPHA MODE ACTIVE for this prompt, level 2");
        assert_eq!(found.as_deref(), Some("alpha"));
    }

    #[test]
    fn hook_text_falls_back_to_only_plugin_declaring_the_event() {
        let home = claude_home();
        let found = catalog(&home).plugin_for_hook_text("Stop", "text found in no script at all");
        assert_eq!(found.as_deref(), Some("beta"));
    }

    #[test]
    fn hook_text_ambiguous_is_none() {
        let home = claude_home();
        let found = catalog(&home)
            .plugin_for_hook_text("UserPromptSubmit", "text found in no script at all");
        assert_eq!(found, None);
    }

    #[test]
    fn hook_text_with_personal_hook_on_event_is_not_guessed() {
        let home = claude_home();
        fs::write(
            home.path().join("settings.json"),
            json!({"hooks": {"Stop": [{"hooks": [{"type": "command", "command": "mine.sh"}]}]}})
                .to_string(),
        )
        .unwrap();
        let found = catalog(&home).plugin_for_hook_text("Stop", "text found in no script at all");
        assert_eq!(found, None);
    }

    #[test]
    fn personal_skill_found_in_home_and_project() {
        let home = claude_home();
        let project = TempDir::new().unwrap();
        fs::create_dir_all(project.path().join(".claude/skills/local")).unwrap();
        let c = catalog(&home);
        assert!(c.is_personal_skill("mine", project.path()));
        assert!(c.is_personal_skill("local", project.path()));
        assert!(!c.is_personal_skill("other", project.path()));
    }

    #[test]
    fn personal_agent_found() {
        let home = claude_home();
        let project = TempDir::new().unwrap();
        let c = catalog(&home);
        assert!(c.is_personal_agent("helper", project.path()));
        assert!(!c.is_personal_agent("stranger", project.path()));
    }

    #[test]
    fn missing_plugins_file_gives_empty_catalog() {
        let home = TempDir::new().unwrap();
        let c = catalog(&home);
        assert!(!c.is_installed("alpha"));
        assert_eq!(c.plugin_for_hook_command("anything"), None);
    }
}
