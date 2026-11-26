//! Turns the entries of one session into domain events.

use std::collections::{HashMap, HashSet};
use std::path::PathBuf;

use serde_json::Value;

use super::attribute::{
    source_for_agent, source_for_hook_command, source_for_mcp_server, source_for_skill,
    source_for_tool,
};
use crate::domain::model::{Component, ElementKey, ElementKind, Event, SourceId};
use crate::domain::tokens::estimate_tokens;
use crate::ports::PluginCatalog;

pub(super) struct SessionBuilder<'a> {
    catalog: &'a dyn PluginCatalog,
    pub cwd: Option<String>,
    pub started_at_unix: Option<i64>,
    pub partial: bool,
    pub events: Vec<Event>,
    seen_messages: HashSet<String>,
    seen_tool_uses: HashSet<String>,
    /// Tool call id → (source, skill or tool name), for content loaded by that call.
    skill_calls: HashMap<String, (SourceId, String)>,
    mcp_calls: HashMap<String, (SourceId, String)>,
    builtin_agents: Vec<String>,
    /// (event, injected text) → hook command, learnt from `hook_success`.
    hook_outputs: HashMap<(String, String), String>,
    /// Texts already emitted from `hook_success`, awaiting their echo in `hook_additional_context`.
    emitted_hook_texts: Vec<(String, String)>,
}

fn strings(value: &Value, field: &str) -> Option<Vec<String>> {
    let list = value.get(field)?.as_array()?;
    Some(
        list.iter()
            .filter_map(|v| v.as_str().map(str::to_string))
            .collect(),
    )
}

/// Rough cost of one image block; its base64 payload says nothing about its token count.
const IMAGE_TOKENS: u64 = 1_500;

/// Estimated tokens of a message or tool-result `content`: a string or a list of blocks.
fn content_tokens(content: &Value) -> u64 {
    match content {
        Value::String(text) => estimate_tokens(text),
        Value::Array(blocks) => blocks
            .iter()
            .map(|block| match block.get("text").and_then(Value::as_str) {
                Some(text) => estimate_tokens(text),
                None if block.get("type").and_then(Value::as_str) == Some("image") => IMAGE_TOKENS,
                None => estimate_tokens(&block.to_string()),
            })
            .sum(),
        other => estimate_tokens(&other.to_string()),
    }
}

/// Name typed as a slash command, from `<command-name>/name</command-name>`.
fn typed_command(text: &str) -> Option<&str> {
    let start = text.find("<command-name>/")? + "<command-name>/".len();
    let end = text[start..].find("</command-name>")?;
    Some(&text[start..start + end])
}

impl<'a> SessionBuilder<'a> {
    pub fn new(catalog: &'a dyn PluginCatalog) -> Self {
        Self {
            catalog,
            cwd: None,
            started_at_unix: None,
            partial: false,
            events: Vec::new(),
            seen_messages: HashSet::new(),
            seen_tool_uses: HashSet::new(),
            skill_calls: HashMap::new(),
            mcp_calls: HashMap::new(),
            builtin_agents: Vec::new(),
            hook_outputs: HashMap::new(),
            emitted_hook_texts: Vec::new(),
        }
    }

    fn cwd_path(&self) -> PathBuf {
        PathBuf::from(self.cwd.as_deref().unwrap_or(""))
    }

    /// Feeds one entry. A known entry whose expected fields are missing marks the session partial.
    pub fn push(&mut self, entry: &Value) {
        let handled = match entry.get("type").and_then(Value::as_str) {
            Some("attachment") => self.attachment(entry.get("attachment")),
            Some("assistant") => self.assistant(entry),
            Some("user") => self.user(entry),
            Some("system") => {
                if entry.get("subtype").and_then(Value::as_str) == Some("compact_boundary") {
                    self.events.push(Event::Compaction);
                }
                Some(())
            }
            _ => Some(()),
        };
        if handled.is_none() {
            self.partial = true;
        }
    }

    fn set(&mut self, source: SourceId, kind: ElementKind, name: &str, text: &str) {
        self.events.push(Event::ElementSet {
            source,
            key: ElementKey {
                kind,
                name: name.to_string(),
            },
            tokens: estimate_tokens(text),
        });
    }

    fn remove(&mut self, kind: ElementKind, name: &str) {
        self.events.push(Event::ElementRemoved {
            key: ElementKey {
                kind,
                name: name.to_string(),
            },
        });
    }

    fn attachment(&mut self, attachment: Option<&Value>) -> Option<()> {
        let a = attachment?;
        match a.get("type")?.as_str()? {
            "skill_listing" => self.skill_listing(a),
            "deferred_tools_record" => self.tools_record(a),
            "deferred_tools_delta" => self.tools_delta(a),
            "mcp_instructions_delta" => self.mcp_instructions(a),
            "agent_listing_delta" => self.agent_listing(a),
            "hook_success" => self.hook_success(a),
            "hook_additional_context" => self.hook_context(a),
            _ => Some(()),
        }
    }

    fn skill_listing(&mut self, a: &Value) -> Option<()> {
        let content = a.get("content")?.as_str()?;
        let names = strings(a, "names")?;
        let known: HashSet<&str> = names.iter().map(String::as_str).collect();
        let mut items: Vec<(&str, String)> = Vec::new();
        for line in content.split('\n') {
            // `- name: description`, or a bare `- name` / `- name:` without one.
            let name = line.strip_prefix("- ").and_then(|rest| {
                let described = rest.split_once(": ").map(|(name, _)| name);
                let bare = rest.strip_suffix(':').unwrap_or(rest);
                described
                    .filter(|n| known.contains(n))
                    .or(Some(bare).filter(|n| known.contains(n)))
            });
            match (name, items.last_mut()) {
                (Some(name), _) => items.push((name, line.to_string())),
                // A description running over several lines belongs to the item above.
                (None, Some((_, text))) => {
                    text.push('\n');
                    text.push_str(line);
                }
                (None, None) => {}
            }
        }
        let cwd = self.cwd_path();
        for (name, text) in items {
            let source = source_for_skill(name, &cwd, self.catalog);
            self.set(source, ElementKind::SkillLine, name, &text);
        }
        Some(())
    }

    fn tools_record(&mut self, a: &Value) -> Option<()> {
        for tool in a.get("entries")?.as_array()? {
            let Some(name) = tool.get("name").and_then(Value::as_str) else {
                continue;
            };
            let Some(source) = source_for_tool(name, self.catalog) else {
                continue;
            };
            if tool
                .get("defer_loading")
                .and_then(Value::as_bool)
                .unwrap_or(false)
            {
                self.set(source, ElementKind::McpToolName, name, name);
            } else {
                let description = tool
                    .get("description")
                    .and_then(Value::as_str)
                    .unwrap_or("");
                let schema = tool
                    .get("input_schema")
                    .map(Value::to_string)
                    .unwrap_or_default();
                let text = format!("{name}{description}{schema}");
                self.set(source, ElementKind::McpToolDefinition, name, &text);
            }
        }
        Some(())
    }

    fn tools_delta(&mut self, a: &Value) -> Option<()> {
        for name in strings(a, "addedNames")? {
            if let Some(source) = source_for_tool(&name, self.catalog) {
                self.set(source, ElementKind::McpToolName, &name, &name);
            }
        }
        for surfaced in a
            .get("surfacedDefinitions")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
        {
            let (Some(name), Some(definition)) = (
                surfaced.get("name").and_then(Value::as_str),
                surfaced.get("definition"),
            ) else {
                continue;
            };
            if let Some(source) = source_for_tool(name, self.catalog) {
                self.set(
                    source,
                    ElementKind::McpToolDefinition,
                    name,
                    &definition.to_string(),
                );
            }
        }
        for name in strings(a, "removedNames").unwrap_or_default() {
            if source_for_tool(&name, self.catalog).is_some() {
                self.remove(ElementKind::McpToolName, &name);
                self.remove(ElementKind::McpToolDefinition, &name);
            }
        }
        Some(())
    }

    fn mcp_instructions(&mut self, a: &Value) -> Option<()> {
        let names = strings(a, "addedNames")?;
        let blocks = strings(a, "addedBlocks")?;
        for (name, block) in names.iter().zip(&blocks) {
            self.set(
                source_for_mcp_server(name),
                ElementKind::McpInstructions,
                name,
                block,
            );
        }
        for name in strings(a, "removedNames").unwrap_or_default() {
            self.remove(ElementKind::McpInstructions, &name);
        }
        Some(())
    }

    fn agent_listing(&mut self, a: &Value) -> Option<()> {
        let types = strings(a, "addedTypes")?;
        let lines = strings(a, "addedLines")?;
        for builtin in strings(a, "builtInTypes").unwrap_or_default() {
            if !self.builtin_agents.contains(&builtin) {
                self.builtin_agents.push(builtin);
            }
        }
        let cwd = self.cwd_path();
        for (agent, line) in types.iter().zip(&lines) {
            let source = source_for_agent(agent, &self.builtin_agents, &cwd, self.catalog);
            self.set(source, ElementKind::AgentLine, agent, line);
        }
        for agent in strings(a, "removedTypes").unwrap_or_default() {
            self.remove(ElementKind::AgentLine, &agent);
        }
        Some(())
    }

    fn add_hook_text(&mut self, source: SourceId, text: &str) {
        self.events.push(Event::ElementAdded {
            source,
            kind: ElementKind::HookText,
            item: None,
            tokens: estimate_tokens(text),
        });
    }

    fn hook_success(&mut self, a: &Value) -> Option<()> {
        let event = a.get("hookEvent")?.as_str()?.to_string();
        let command = a.get("command")?.as_str()?;
        let stdout = a.get("stdout").and_then(Value::as_str).unwrap_or("");

        // Plain-text output handed to the model is repeated in `content`.
        let shown = a
            .get("content")
            .and_then(Value::as_str)
            .unwrap_or("")
            .trim();
        let source = source_for_hook_command(command, &self.cwd_path(), self.catalog);
        self.events.push(Event::HookRan {
            source: source.clone(),
        });
        if !shown.is_empty() {
            self.add_hook_text(source, shown);
            self.emitted_hook_texts
                .push((event.clone(), shown.to_string()));
        }

        let injected = match serde_json::from_str::<Value>(stdout) {
            Ok(json) => json
                .pointer("/hookSpecificOutput/additionalContext")
                .and_then(Value::as_str)
                .map(str::to_string),
            Err(_) => Some(stdout.to_string()),
        };
        if let Some(text) = injected
            .map(|t| t.trim().to_string())
            .filter(|t| !t.is_empty())
        {
            self.hook_outputs.insert((event, text), command.to_string());
        }
        Some(())
    }

    fn hook_context(&mut self, a: &Value) -> Option<()> {
        let event = a.get("hookEvent")?.as_str()?.to_string();
        let texts = match a.get("content")? {
            Value::String(text) => vec![text.clone()],
            _ => strings(a, "content")?,
        };
        for text in texts {
            let key = (event.clone(), text.trim().to_string());
            if key.1.is_empty() {
                continue;
            }
            if let Some(i) = self.emitted_hook_texts.iter().position(|e| *e == key) {
                self.emitted_hook_texts.swap_remove(i);
                continue;
            }
            let cwd = self.cwd_path();
            let source = match self.hook_outputs.get(&key) {
                Some(command) => source_for_hook_command(command, &cwd, self.catalog),
                None => match self.catalog.plugin_for_hook_text(&event, &key.1, &cwd) {
                    Some(plugin) => SourceId::Plugin(plugin),
                    None => SourceId::UnattributedHooks,
                },
            };
            self.add_hook_text(source, &key.1);
        }
        Some(())
    }

    fn assistant(&mut self, entry: &Value) -> Option<()> {
        let message = entry.get("message")?;
        if message.get("model").and_then(Value::as_str) == Some("<synthetic>") {
            return Some(());
        }
        let id = message.get("id")?.as_str()?;
        if self.seen_messages.insert(id.to_string()) {
            self.events.push(Event::Request);
        }
        let cwd = self.cwd_path();
        for block in message
            .get("content")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
        {
            if block.get("type").and_then(Value::as_str) != Some("tool_use") {
                continue;
            }
            let (Some(call), Some(name)) = (
                block.get("id").and_then(Value::as_str),
                block.get("name").and_then(Value::as_str),
            ) else {
                continue;
            };
            if !self.seen_tool_uses.insert(call.to_string()) {
                continue;
            }
            let input = |field: &str| {
                block
                    .pointer(&format!("/input/{field}"))
                    .and_then(Value::as_str)
            };
            let (source, component, item) = match name {
                "Skill" => {
                    let Some(skill) = input("skill") else {
                        continue;
                    };
                    let source = source_for_skill(skill, &cwd, self.catalog);
                    self.skill_calls
                        .insert(call.to_string(), (source.clone(), skill.to_string()));
                    (source, Component::Skills, skill)
                }
                "Agent" => {
                    let Some(agent) = input("subagent_type") else {
                        continue;
                    };
                    let source = source_for_agent(agent, &self.builtin_agents, &cwd, self.catalog);
                    (source, Component::Agents, agent)
                }
                tool => {
                    let Some(source) = source_for_tool(tool, self.catalog) else {
                        continue;
                    };
                    self.mcp_calls
                        .insert(call.to_string(), (source.clone(), tool.to_string()));
                    (source, Component::Mcp, tool)
                }
            };
            self.events.push(Event::Use {
                source,
                component,
                item: item.to_string(),
            });
        }
        Some(())
    }

    fn add_loaded(&mut self, call: (SourceId, String), kind: ElementKind, content: &Value) {
        self.events.push(Event::ElementAdded {
            source: call.0,
            kind,
            item: Some(call.1),
            tokens: content_tokens(content),
        });
    }

    fn user(&mut self, entry: &Value) -> Option<()> {
        let content = entry.get("message")?.get("content")?;
        let skill_call = entry
            .get("sourceToolUseID")
            .and_then(Value::as_str)
            .and_then(|id| self.skill_calls.get(id).cloned());
        if let Some(call) = skill_call {
            self.add_loaded(call, ElementKind::SkillBody, content);
            return Some(());
        }
        if let Some(name) = content.as_str().and_then(typed_command) {
            // A skill run by typing `/name`: no `Skill` tool call records it.
            let source = source_for_skill(name, &self.cwd_path(), self.catalog);
            if source != SourceId::BuiltIn {
                self.events.push(Event::Use {
                    source,
                    component: Component::Skills,
                    item: name.to_string(),
                });
            }
            return Some(());
        }
        for block in content.as_array().into_iter().flatten() {
            if block.get("type").and_then(Value::as_str) != Some("tool_result") {
                continue;
            }
            let call = block
                .get("tool_use_id")
                .and_then(Value::as_str)
                .and_then(|id| self.mcp_calls.get(id).cloned());
            if let (Some(call), Some(result)) = (call, block.get("content")) {
                self.add_loaded(call, ElementKind::McpToolResult, result);
            }
        }
        Some(())
    }
}
