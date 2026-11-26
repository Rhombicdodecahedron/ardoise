//! Reads Claude Code session transcripts (`<projects>/<project>/<session>.jsonl`).

pub mod attribute;
mod entry;

use std::collections::{BTreeMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

use serde_json::Value;

use crate::domain::model::Session;
use crate::ports::{Period, PluginCatalog, ReadStats, SessionSource};
use entry::SessionBuilder;

pub struct JsonlSessionSource<'a> {
    projects_dir: PathBuf,
    catalog: &'a dyn PluginCatalog,
}

impl<'a> JsonlSessionSource<'a> {
    pub fn new(projects_dir: PathBuf, catalog: &'a dyn PluginCatalog) -> Self {
        Self {
            projects_dir,
            catalog,
        }
    }

    /// Whether there is any session history to read at all.
    pub fn has_session_files(&self) -> bool {
        !self.session_files().is_empty()
    }

    /// Main-conversation files only: exactly `<projects>/<project>/<file>.jsonl`, sorted.
    fn session_files(&self) -> Vec<PathBuf> {
        let mut files = Vec::new();
        for project in fs::read_dir(&self.projects_dir)
            .into_iter()
            .flatten()
            .flatten()
        {
            for file in fs::read_dir(project.path()).into_iter().flatten().flatten() {
                let path = file.path();
                if path.is_file() && path.extension().is_some_and(|e| e == "jsonl") {
                    files.push(path);
                }
            }
        }
        files.sort();
        files
    }
}

fn modified_unix(path: &Path) -> Option<i64> {
    let modified = fs::metadata(path).ok()?.modified().ok()?;
    Some(modified.duration_since(UNIX_EPOCH).ok()?.as_secs() as i64)
}

/// Parses `YYYY-MM-DDTHH:MM:SS[.fff]Z` (UTC) into Unix seconds.
pub(crate) fn parse_timestamp(text: &str) -> Option<i64> {
    let bytes = text.as_bytes();
    if bytes.len() < 20 || !text.ends_with('Z') || !text.is_ascii() {
        return None;
    }
    let shape_ok = bytes[4] == b'-'
        && bytes[7] == b'-'
        && bytes[10] == b'T'
        && bytes[13] == b':'
        && bytes[16] == b':';
    if !shape_ok {
        return None;
    }
    let number = |range: std::ops::Range<usize>| text[range].parse::<i64>().ok();
    let (year, month, day) = (number(0..4)?, number(5..7)?, number(8..10)?);
    let (hour, minute, second) = (number(11..13)?, number(14..16)?, number(17..19)?);
    // Days since 1970-01-01 for a proleptic Gregorian date.
    let y = if month <= 2 { year - 1 } else { year };
    let era = y.div_euclid(400);
    let year_of_era = y.rem_euclid(400);
    let day_of_year = (153 * (month + if month > 2 { -3 } else { 9 }) + 2) / 5 + day - 1;
    let day_of_era = year_of_era * 365 + year_of_era / 4 - year_of_era / 100 + day_of_year;
    let days = era * 146_097 + day_of_era - 719_468;
    Some(days * 86_400 + hour * 3_600 + minute * 60 + second)
}

impl SessionSource for JsonlSessionSource<'_> {
    fn sessions(&self, period: &Period) -> anyhow::Result<(Vec<Session>, ReadStats)> {
        let mut stats = ReadStats::default();
        let mut builders: BTreeMap<String, SessionBuilder> = BTreeMap::new();
        let mut seen_entries: HashSet<String> = HashSet::new();

        for path in self.session_files() {
            // A file untouched since before the period cannot hold a session started within it.
            if let (Some(since), Some(modified)) = (period.since_unix, modified_unix(&path))
                && modified < since
            {
                continue;
            }
            let Ok(bytes) = fs::read(&path) else { continue };
            let file_session = path
                .file_stem()
                .map(|s| s.to_string_lossy().into_owned())
                .unwrap_or_default();

            for line in bytes.split(|&b| b == b'\n') {
                if line.iter().all(u8::is_ascii_whitespace) {
                    continue;
                }
                let Ok(entry) = serde_json::from_slice::<Value>(line) else {
                    builders
                        .entry(file_session.clone())
                        .or_insert_with(|| SessionBuilder::new(self.catalog))
                        .partial = true;
                    continue;
                };
                if entry.get("isSidechain").and_then(Value::as_bool) == Some(true) {
                    continue;
                }
                if let Some(uuid) = entry.get("uuid").and_then(Value::as_str)
                    && !seen_entries.insert(uuid.to_string())
                {
                    continue;
                }
                if let Some(version) = entry.get("version").and_then(Value::as_str)
                    && !stats.versions.contains(version)
                {
                    stats.versions.insert(version.to_string());
                }
                let id = entry
                    .get("sessionId")
                    .and_then(Value::as_str)
                    .unwrap_or(&file_session);
                let builder = builders
                    .entry(id.to_string())
                    .or_insert_with(|| SessionBuilder::new(self.catalog));
                if builder.cwd.is_none() {
                    builder.cwd = entry.get("cwd").and_then(Value::as_str).map(str::to_string);
                }
                let at = entry
                    .get("timestamp")
                    .and_then(Value::as_str)
                    .and_then(parse_timestamp);
                if let Some(at) = at {
                    builder.started_at_unix =
                        Some(builder.started_at_unix.map_or(at, |start| start.min(at)));
                }
                builder.push(&entry);
            }
        }

        let mut sessions: Vec<Session> = builders
            .into_iter()
            .filter(|(_, b)| match period.since_unix {
                Some(since) => b.started_at_unix.is_some_and(|start| start >= since),
                None => true,
            })
            .filter(|(_, b)| match &period.project {
                Some(project) => Path::new(b.cwd.as_deref().unwrap_or("")).starts_with(project),
                None => true,
            })
            .map(|(id, b)| Session {
                id,
                cwd: b.cwd.unwrap_or_default(),
                started_at_unix: b.started_at_unix.unwrap_or(0),
                partial: b.partial,
                events: b.events,
            })
            .collect();
        sessions.sort_by(|a, b| {
            a.started_at_unix
                .cmp(&b.started_at_unix)
                .then(a.id.cmp(&b.id))
        });
        Ok((sessions, stats))
    }
}

#[cfg(test)]
mod tests {
    use super::attribute::tests::FakeCatalog;
    use super::*;
    use crate::domain::model::{Component, ElementKey, ElementKind, Event, Session, SourceId};
    use crate::domain::tokens::estimate_tokens;
    use crate::ports::{Period, SessionSource};
    use std::fs;
    use std::path::PathBuf;

    use serde_json::{Value, json};
    use tempfile::TempDir;

    const TS: &str = "2026-11-20T10:00:00.000Z";
    const TS_UNIX: i64 = 1_795_168_800;

    fn catalog() -> FakeCatalog {
        FakeCatalog {
            installed: vec!["alpha", "beta"],
            hook_commands: vec![("run.sh", "alpha"), ("Loading beta...", "beta")],
            hook_texts: vec![("BETA REMINDER", "beta")],
            personal_hook_commands: vec!["mine.sh"],
        }
    }

    /// Adds the fields every transcript line carries.
    fn line(n: usize, mut body: Value) -> Value {
        let common = json!({
            "uuid": format!("u{n}"), "sessionId": "s1", "timestamp": TS,
            "version": "2.1.330", "cwd": "/work/proj", "isSidechain": false
        });
        for (k, v) in common.as_object().unwrap() {
            body.as_object_mut()
                .unwrap()
                .entry(k.clone())
                .or_insert(v.clone());
        }
        body
    }

    fn attachment(n: usize, payload: Value) -> Value {
        line(n, json!({"type": "attachment", "attachment": payload}))
    }

    fn assistant(n: usize, message_id: &str, content: Value) -> Value {
        line(
            n,
            json!({"type": "assistant", "message": {
                "id": message_id, "model": "claude-x", "role": "assistant", "content": content
            }}),
        )
    }

    fn write(dir: &TempDir, relative: &str, lines: &[Value]) {
        let text: String = lines.iter().map(|l| format!("{l}\n")).collect();
        write_raw(dir, relative, &text);
    }

    fn write_raw(dir: &TempDir, relative: &str, text: &str) {
        let path = dir.path().join(relative);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, text).unwrap();
    }

    fn read_with(dir: &TempDir, period: &Period) -> (Vec<Session>, crate::ports::ReadStats) {
        let catalog = catalog();
        JsonlSessionSource::new(dir.path().to_path_buf(), &catalog)
            .sessions(period)
            .unwrap()
    }

    fn read(dir: &TempDir) -> Vec<Session> {
        read_with(dir, &Period::default()).0
    }

    /// Events of the single session made of `lines`.
    fn events(lines: &[Value]) -> Vec<Event> {
        let dir = TempDir::new().unwrap();
        write(&dir, "proj/s1.jsonl", lines);
        let mut sessions = read(&dir);
        assert_eq!(sessions.len(), 1);
        sessions.remove(0).events
    }

    fn plugin(name: &str) -> SourceId {
        SourceId::Plugin(name.into())
    }

    fn set(source: SourceId, kind: ElementKind, name: &str, text: &str) -> Event {
        Event::ElementSet {
            source,
            key: ElementKey {
                kind,
                name: name.into(),
            },
            tokens: estimate_tokens(text),
        }
    }

    fn removed(kind: ElementKind, name: &str) -> Event {
        Event::ElementRemoved {
            key: ElementKey {
                kind,
                name: name.into(),
            },
        }
    }

    fn hook_text(source: SourceId, text: &str) -> Event {
        Event::ElementAdded {
            source,
            kind: ElementKind::HookText,
            item: None,
            tokens: estimate_tokens(text),
        }
    }

    #[test]
    fn skill_listing_gives_one_element_per_skill() {
        let got = events(&[attachment(
            1,
            json!({
                "type": "skill_listing",
                "content": "- alpha:one: Does one\n  continued line\n- mine: My skill\n- builtin-x: Built in",
                "names": ["alpha:one", "mine", "builtin-x"], "isInitial": true
            }),
        )]);
        assert_eq!(
            got,
            vec![
                set(
                    plugin("alpha"),
                    ElementKind::SkillLine,
                    "alpha:one",
                    "- alpha:one: Does one\n  continued line"
                ),
                set(
                    SourceId::PersonalSkills,
                    ElementKind::SkillLine,
                    "mine",
                    "- mine: My skill"
                ),
                set(
                    SourceId::BuiltIn,
                    ElementKind::SkillLine,
                    "builtin-x",
                    "- builtin-x: Built in"
                ),
            ]
        );
    }

    #[test]
    fn uninstalled_plugin_still_attributed_by_prefix() {
        let got = events(&[attachment(
            1,
            json!({
                "type": "skill_listing", "content": "- gone:thing: Old", "names": ["gone:thing"]
            }),
        )]);
        assert_eq!(
            got,
            vec![set(
                plugin("gone"),
                ElementKind::SkillLine,
                "gone:thing",
                "- gone:thing: Old"
            )]
        );
    }

    #[test]
    fn mcp_tools_deferred_then_loaded_then_removed() {
        let schema = json!({"type": "object"});
        let definition = json!({"name": "mcp__plugin_alpha_srv__run", "description": "Runs", "input_schema": schema});
        let got = events(&[
            attachment(
                1,
                json!({"type": "deferred_tools_record", "entries": [
                    {"name": "mcp__plugin_alpha_srv__run", "description": "Runs", "input_schema": schema, "defer_loading": true},
                    {"name": "Bash", "description": "Shell", "input_schema": schema, "defer_loading": false},
                    {"name": "mcp__figma__shot", "description": "Take", "input_schema": schema, "defer_loading": false}
                ]}),
            ),
            attachment(
                2,
                json!({"type": "deferred_tools_delta",
                    "addedNames": ["mcp__figma__new", "CronCreate"],
                    "removedNames": ["mcp__figma__shot"],
                    "surfacedDefinitions": [{"name": "mcp__plugin_alpha_srv__run", "definition": definition}]
                }),
            ),
        ]);
        let figma = || SourceId::McpServer("figma".into());
        assert_eq!(
            got,
            vec![
                set(
                    plugin("alpha"),
                    ElementKind::McpToolName,
                    "mcp__plugin_alpha_srv__run",
                    "mcp__plugin_alpha_srv__run"
                ),
                set(
                    figma(),
                    ElementKind::McpToolDefinition,
                    "mcp__figma__shot",
                    &format!("mcp__figma__shotTake{schema}")
                ),
                set(
                    figma(),
                    ElementKind::McpToolName,
                    "mcp__figma__new",
                    "mcp__figma__new"
                ),
                set(
                    plugin("alpha"),
                    ElementKind::McpToolDefinition,
                    "mcp__plugin_alpha_srv__run",
                    &definition.to_string()
                ),
                removed(ElementKind::McpToolName, "mcp__figma__shot"),
                removed(ElementKind::McpToolDefinition, "mcp__figma__shot"),
            ]
        );
    }

    #[test]
    fn mcp_instructions_added_and_removed() {
        let got = events(&[attachment(
            1,
            json!({"type": "mcp_instructions_delta",
                "addedNames": ["plugin:alpha:srv", "claude.ai Figma"],
                "addedBlocks": ["## alpha block", "## figma block"],
                "removedNames": ["old"]
            }),
        )]);
        assert_eq!(
            got,
            vec![
                set(
                    plugin("alpha"),
                    ElementKind::McpInstructions,
                    "plugin:alpha:srv",
                    "## alpha block"
                ),
                set(
                    SourceId::McpServer("claude_ai_Figma".into()),
                    ElementKind::McpInstructions,
                    "claude.ai Figma",
                    "## figma block"
                ),
                removed(ElementKind::McpInstructions, "old"),
            ]
        );
    }

    #[test]
    fn agents_listed_and_launched() {
        let got = events(&[
            attachment(
                1,
                json!({"type": "agent_listing_delta",
                    "addedTypes": ["Explore", "alpha:reviewer", "helper"],
                    "addedLines": ["- Explore: search", "- alpha:reviewer: reviews", "- helper: helps"],
                    "builtInTypes": ["Explore"], "removedTypes": ["gone"]
                }),
            ),
            assistant(
                2,
                "m1",
                json!([
                    {"type": "tool_use", "id": "t1", "name": "Agent", "input": {"subagent_type": "alpha:reviewer"}}
                ]),
            ),
        ]);
        assert_eq!(
            got,
            vec![
                set(
                    SourceId::BuiltIn,
                    ElementKind::AgentLine,
                    "Explore",
                    "- Explore: search"
                ),
                set(
                    plugin("alpha"),
                    ElementKind::AgentLine,
                    "alpha:reviewer",
                    "- alpha:reviewer: reviews"
                ),
                set(
                    SourceId::PersonalAgents,
                    ElementKind::AgentLine,
                    "helper",
                    "- helper: helps"
                ),
                removed(ElementKind::AgentLine, "gone"),
                Event::Request,
                Event::Use {
                    source: plugin("alpha"),
                    component: Component::Agents,
                    item: "alpha:reviewer".into()
                },
            ]
        );
    }

    fn hook_success(n: usize, event: &str, command: &str, stdout: &str, content: &str) -> Value {
        attachment(
            n,
            json!({"type": "hook_success", "hookEvent": event, "hookName": event,
            "command": command, "stdout": stdout, "content": content, "toolUseID": "shared"}),
        )
    }

    fn hook_context(n: usize, event: &str, texts: &[&str]) -> Value {
        attachment(
            n,
            json!({"type": "hook_additional_context", "hookEvent": event, "content": texts}),
        )
    }

    #[test]
    fn hook_text_attributed_to_the_hook_that_produced_it() {
        let alpha_out =
            json!({"hookSpecificOutput": {"additionalContext": "ALPHA CONTEXT TEXT"}}).to_string();
        let mine_out =
            json!({"hookSpecificOutput": {"additionalContext": "personal text"}}).to_string();
        let got = events(&[
            hook_success(1, "SessionStart", "run.sh", &alpha_out, ""),
            hook_success(
                2,
                "SessionStart",
                "Loading beta...",
                "plain beta text",
                "plain beta text",
            ),
            hook_context(
                3,
                "SessionStart",
                &["ALPHA CONTEXT TEXT", "plain beta text"],
            ),
            hook_context(4, "UserPromptSubmit", &["BETA REMINDER each prompt"]),
            hook_context(5, "UserPromptSubmit", &["mystery text"]),
            hook_success(6, "PreToolUse", "mine.sh", &mine_out, ""),
            hook_context(7, "PreToolUse", &["personal text"]),
        ]);
        let ran = |source: SourceId| Event::HookRan { source };
        assert_eq!(
            got,
            vec![
                ran(plugin("alpha")),
                ran(plugin("beta")),
                hook_text(plugin("beta"), "plain beta text"),
                hook_text(plugin("alpha"), "ALPHA CONTEXT TEXT"),
                hook_text(plugin("beta"), "BETA REMINDER each prompt"),
                hook_text(SourceId::UnattributedHooks, "mystery text"),
                ran(SourceId::PersonalHooks),
                hook_text(SourceId::PersonalHooks, "personal text"),
            ]
        );
    }

    #[test]
    fn hook_that_prints_nothing_still_counts_as_having_run() {
        let got = events(&[hook_success(1, "PreToolUse", "run.sh", "{}", "")]);
        assert_eq!(
            got,
            vec![Event::HookRan {
                source: plugin("alpha")
            }]
        );
    }

    #[test]
    fn image_tool_results_get_a_flat_estimate_not_their_base64_size() {
        let tool = "mcp__figma__shot";
        let got = events(&[
            assistant(
                1,
                "m1",
                json!([{"type": "tool_use", "id": "t1", "name": tool, "input": {}}]),
            ),
            line(
                2,
                json!({"type": "user", "message": {"role": "user", "content": [
                    {"type": "tool_result", "tool_use_id": "t1", "content": [
                        {"type": "text", "text": "done"},
                        {"type": "image", "source": {"type": "base64", "data": "A".repeat(400_000)}}
                    ]}
                ]}}),
            ),
        ]);
        let Some(Event::ElementAdded { tokens, .. }) = got.last() else {
            panic!("{got:?}")
        };
        assert_eq!(*tokens, estimate_tokens("done") + 1_500);
    }

    #[test]
    fn typed_slash_command_counts_as_a_use_of_the_plugin_skill() {
        let typed = |n: usize, name: &str| {
            line(
                n,
                json!({"type": "user", "message": {"role": "user",
            "content": format!("<command-name>/{name}</command-name>\n<command-message>x</command-message>")}}),
            )
        };
        let got = events(&[typed(1, "alpha:one"), typed(2, "mine"), typed(3, "login")]);
        assert_eq!(
            got,
            vec![
                Event::Use {
                    source: plugin("alpha"),
                    component: Component::Skills,
                    item: "alpha:one".into()
                },
                Event::Use {
                    source: SourceId::PersonalSkills,
                    component: Component::Skills,
                    item: "mine".into()
                },
            ]
        );
    }

    #[test]
    fn skill_line_without_description_is_its_own_item() {
        let got = events(&[attachment(
            1,
            json!({
                "type": "skill_listing",
                "content": "- alpha:one: Does one\n- beta:bare\n- beta:colon:",
                "names": ["alpha:one", "beta:bare", "beta:colon"]
            }),
        )]);
        assert_eq!(
            got,
            vec![
                set(
                    plugin("alpha"),
                    ElementKind::SkillLine,
                    "alpha:one",
                    "- alpha:one: Does one"
                ),
                set(
                    plugin("beta"),
                    ElementKind::SkillLine,
                    "beta:bare",
                    "- beta:bare"
                ),
                set(
                    plugin("beta"),
                    ElementKind::SkillLine,
                    "beta:colon",
                    "- beta:colon:"
                ),
            ]
        );
    }

    #[test]
    fn skill_and_mcp_usage_with_loaded_content() {
        let tool = "mcp__plugin_alpha_srv__run";
        let got = events(&[
            assistant(
                1,
                "m1",
                json!([{"type": "tool_use", "id": "t1", "name": "Skill", "input": {"skill": "alpha:one"}}]),
            ),
            line(
                2,
                json!({"type": "user", "isMeta": true, "sourceToolUseID": "t1",
                "message": {"role": "user", "content": [{"type": "text", "text": "SKILL BODY TEXT"}]}}),
            ),
            assistant(
                3,
                "m2",
                json!([{"type": "tool_use", "id": "t2", "name": tool, "input": {}}]),
            ),
            line(
                4,
                json!({"type": "user", "message": {"role": "user", "content": [
                    {"type": "tool_result", "tool_use_id": "t2", "content": [{"type": "text", "text": "result text"}]},
                    {"type": "tool_result", "tool_use_id": "other", "content": "not ours"}
                ]}}),
            ),
        ]);
        assert_eq!(
            got,
            vec![
                Event::Request,
                Event::Use {
                    source: plugin("alpha"),
                    component: Component::Skills,
                    item: "alpha:one".into()
                },
                Event::ElementAdded {
                    source: plugin("alpha"),
                    kind: ElementKind::SkillBody,
                    item: Some("alpha:one".into()),
                    tokens: estimate_tokens("SKILL BODY TEXT")
                },
                Event::Request,
                Event::Use {
                    source: plugin("alpha"),
                    component: Component::Mcp,
                    item: tool.into()
                },
                Event::ElementAdded {
                    source: plugin("alpha"),
                    kind: ElementKind::McpToolResult,
                    item: Some(tool.into()),
                    tokens: estimate_tokens("result text")
                },
            ]
        );
    }

    #[test]
    fn duplicate_message_ids_give_one_request() {
        let text = json!([{"type": "text", "text": "hi"}]);
        let got = events(&[
            assistant(1, "m1", text.clone()),
            assistant(2, "m1", text.clone()),
            assistant(3, "m1", text),
        ]);
        assert_eq!(got, vec![Event::Request]);
    }

    #[test]
    fn synthetic_assistant_messages_are_not_requests() {
        let got = events(&[line(
            1,
            json!({"type": "assistant", "message": {
                "id": "m1", "model": "<synthetic>", "content": [{"type": "text", "text": "API error"}]
            }}),
        )]);
        assert_eq!(got, vec![]);
    }

    #[test]
    fn compaction_boundary_is_reported() {
        let got = events(&[line(
            1,
            json!({"type": "system", "subtype": "compact_boundary"}),
        )]);
        assert_eq!(got, vec![Event::Compaction]);
    }

    #[test]
    fn broken_lines_skipped_and_session_partial() {
        let dir = TempDir::new().unwrap();
        let good = assistant(1, "m1", json!([]));
        let text = format!(
            "{good}\n{{not json\n\n{}",
            r#"{"type":"assistant","sessionId":"s1","mess"#
        );
        write_raw(&dir, "proj/s1.jsonl", &text);
        let sessions = read(&dir);
        assert_eq!(sessions.len(), 1);
        assert!(sessions[0].partial);
        assert_eq!(sessions[0].events, vec![Event::Request]);
    }

    #[test]
    fn known_entry_with_missing_fields_marks_session_partial() {
        let dir = TempDir::new().unwrap();
        write(
            &dir,
            "proj/s1.jsonl",
            &[attachment(1, json!({"type": "skill_listing"}))],
        );
        let sessions = read(&dir);
        assert!(sessions[0].partial);
        assert_eq!(sessions[0].events, vec![]);
    }

    #[test]
    fn unknown_entry_type_does_not_mark_partial() {
        let dir = TempDir::new().unwrap();
        write(
            &dir,
            "proj/s1.jsonl",
            &[
                line(1, json!({"type": "brand-new-thing", "payload": 1})),
                attachment(2, json!({"type": "brand_new_attachment"})),
                assistant(3, "m1", json!([])),
            ],
        );
        let sessions = read(&dir);
        assert!(!sessions[0].partial);
        assert_eq!(sessions[0].events, vec![Event::Request]);
    }

    #[test]
    fn subagent_files_and_sidechain_rows_ignored() {
        let dir = TempDir::new().unwrap();
        let mut side = assistant(2, "m2", json!([]));
        side["isSidechain"] = json!(true);
        write(
            &dir,
            "proj/s1.jsonl",
            &[assistant(1, "m1", json!([])), side],
        );
        write(
            &dir,
            "proj/s1/subagents/agent-a.jsonl",
            &[assistant(3, "m3", json!([]))],
        );
        let sessions = read(&dir);
        assert_eq!(sessions.len(), 1);
        assert_eq!(sessions[0].events, vec![Event::Request]);
    }

    #[test]
    fn session_identity_start_and_cwd() {
        let dir = TempDir::new().unwrap();
        let mut later = assistant(2, "m2", json!([]));
        later["timestamp"] = json!("2026-11-20T10:00:05.250Z");
        write(
            &dir,
            "proj/s1.jsonl",
            &[assistant(1, "m1", json!([])), later],
        );
        let sessions = read(&dir);
        assert_eq!(sessions[0].id, "s1");
        assert_eq!(sessions[0].cwd, "/work/proj");
        assert_eq!(sessions[0].started_at_unix, TS_UNIX);
    }

    #[test]
    fn entries_repeated_in_another_file_count_once() {
        let dir = TempDir::new().unwrap();
        let a = assistant(1, "m1", json!([]));
        let b = assistant(2, "m2", json!([]));
        write(&dir, "proj/a.jsonl", std::slice::from_ref(&a));
        write(&dir, "proj/b.jsonl", &[a, b]);
        let sessions = read(&dir);
        assert_eq!(sessions.len(), 1);
        assert_eq!(sessions[0].events, vec![Event::Request, Event::Request]);
    }

    #[test]
    fn since_filter_keeps_sessions_started_at_or_after() {
        let dir = TempDir::new().unwrap();
        write(&dir, "proj/s1.jsonl", &[assistant(1, "m1", json!([]))]);
        let at = Period {
            since_unix: Some(TS_UNIX),
            project: None,
        };
        let after = Period {
            since_unix: Some(TS_UNIX + 1),
            project: None,
        };
        assert_eq!(read_with(&dir, &at).0.len(), 1);
        assert_eq!(read_with(&dir, &after).0.len(), 0);
    }

    #[test]
    fn project_filter_matches_cwd_and_subdirectories() {
        let dir = TempDir::new().unwrap();
        write(&dir, "proj/s1.jsonl", &[assistant(1, "m1", json!([]))]);
        let period = |p: &str| Period {
            since_unix: None,
            project: Some(PathBuf::from(p)),
        };
        assert_eq!(read_with(&dir, &period("/work")).0.len(), 1);
        assert_eq!(read_with(&dir, &period("/work/proj")).0.len(), 1);
        assert_eq!(read_with(&dir, &period("/work/pro")).0.len(), 0);
        assert_eq!(read_with(&dir, &period("/elsewhere")).0.len(), 0);
    }

    #[test]
    fn versions_collected() {
        let dir = TempDir::new().unwrap();
        let mut newer = assistant(2, "m2", json!([]));
        newer["version"] = json!("2.1.332");
        write(
            &dir,
            "proj/s1.jsonl",
            &[assistant(1, "m1", json!([])), newer],
        );
        let versions: Vec<String> = read_with(&dir, &Period::default())
            .1
            .versions
            .into_iter()
            .collect();
        assert_eq!(versions, vec!["2.1.330", "2.1.332"]);
    }

    #[test]
    fn missing_projects_directory_gives_no_sessions() {
        let dir = TempDir::new().unwrap();
        let catalog = catalog();
        let source = JsonlSessionSource::new(dir.path().join("absent"), &catalog);
        assert_eq!(source.sessions(&Period::default()).unwrap().0.len(), 0);
    }

    #[test]
    fn timestamps_parse_to_unix_seconds() {
        assert_eq!(parse_timestamp("1970-01-01T00:00:00Z"), Some(0));
        assert_eq!(parse_timestamp(TS), Some(TS_UNIX));
        assert_eq!(
            parse_timestamp("2024-02-29T23:59:59.999Z"),
            Some(1_709_251_199)
        );
        assert_eq!(parse_timestamp("yesterday"), None);
    }
}
